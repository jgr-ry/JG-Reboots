//! App icons. JG Reboots ships no copies of other vendors' logos: the first time an app is
//! shown, its icon is fetched from the vendor's own website (the `<link rel="icon">` /
//! `apple-touch-icon` of its homepage, or an explicit official URL in the catalog) and kept
//! in a local cache. Until then, and if that fails, the UI draws a monogram.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{Duration, SystemTime},
};

use base64::Engine;
use regex::Regex;
use ureq::ResponseExt;

use crate::catalog::App;

/// Icons are refreshed after this long.
const MAX_AGE: Duration = Duration::from_secs(30 * 24 * 3600);
/// A failed lookup is retried after this long.
const RETRY_AFTER: Duration = Duration::from_secs(24 * 3600);
const MAX_ICON_BYTES: u64 = 1 << 20;
const MAX_HTML_BYTES: u64 = 2 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub url: String,
    /// Larger is better; SVG counts as very large.
    pub score: u32,
}

/// The `<link>` icons a page declares, best first. Relative URLs are resolved against `base`.
pub fn parse_icon_links(html: &str, base: &str) -> Vec<Candidate> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<link\b[^>]*>").unwrap());
    static ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)\b(rel|href|sizes|type)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#).unwrap());
    let mut out = Vec::new();
    for tag in LINK.find_iter(html) {
        let (mut rel, mut href, mut sizes, mut ty) = (String::new(), String::new(), String::new(), String::new());
        for c in ATTR.captures_iter(tag.as_str()) {
            let v = c.get(2).or(c.get(3)).or(c.get(4)).map(|m| m.as_str()).unwrap_or("").to_string();
            match c[1].to_ascii_lowercase().as_str() {
                "rel" => rel = v.to_ascii_lowercase(),
                "href" => href = v,
                "sizes" => sizes = v.to_ascii_lowercase(),
                _ => ty = v.to_ascii_lowercase(),
            }
        }
        let rels: Vec<&str> = rel.split_whitespace().collect();
        let is_apple = rels.iter().any(|r| r.starts_with("apple-touch-icon"));
        let is_icon = rels.contains(&"icon") || is_apple;
        if !is_icon || href.is_empty() || href.starts_with("data:") {
            continue;
        }
        let Some(url) = resolve(base, &decode_entities(&href)) else { continue };
        let lower = url.to_ascii_lowercase();
        let size = sizes.split_whitespace().filter_map(|s| s.split('x').next()?.parse::<u32>().ok()).max().unwrap_or(if is_apple { 180 } else { 32 });
        let score = if ty.contains("svg") || lower.split('?').next().unwrap_or("").ends_with(".svg") || sizes == "any" {
            1000
        } else {
            // 512 px beats 180 px, but a huge PWA splash is not better than a crisp 256.
            size.min(512)
        };
        out.push(Candidate { url, score });
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.score));
    out.dedup_by(|a, b| a.url == b.url);
    out
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&").replace("&#x2F;", "/").replace("&#47;", "/")
}

/// Resolves `href` against `base` (absolute, protocol-relative, root-relative or relative).
pub fn resolve(base: &str, href: &str) -> Option<String> {
    let href = href.trim();
    if href.starts_with("https://") {
        return Some(href.to_string());
    }
    if href.starts_with("http://") {
        return None; // https only
    }
    let (scheme_host, path) = split_origin(base)?;
    if let Some(rest) = href.strip_prefix("//") {
        return Some(format!("https://{rest}"));
    }
    if href.starts_with('/') {
        return Some(format!("{scheme_host}{href}"));
    }
    let dir = match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "/",
    };
    Some(format!("{scheme_host}{dir}{href}"))
}

/// "https://a.com/x/y" → ("https://a.com", "/x/y").
fn split_origin(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://")?;
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    match rest.find('/') {
        Some(i) => Some((format!("https://{}", &rest[..i]), rest[i..].to_string())),
        None => Some((format!("https://{rest}"), "/".into())),
    }
}

/// Image type from the first bytes. Anything else is refused.
pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0, 0, 1, 0]) {
        Some("image/x-icon")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_ascii_lowercase();
        let head = head.trim_start_matches('\u{feff}').trim_start();
        (head.starts_with("<svg") || (head.starts_with("<?xml") && head.contains("<svg"))).then_some("image/svg+xml")
    }
}

pub fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// Sites differ: some refuse anything that doesn't look like a browser, others refuse
/// anything that looks like a browser but isn't one. We try our own name first.
const USER_AGENTS: [&str; 2] = [
    concat!("JG-Reboots/", env!("CARGO_PKG_VERSION"), " (+https://github.com/jgr-ry)"),
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0 Safari/537.36",
];

fn agent(ua: &str) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).user_agent(ua).build().into()
}

fn get_bytes(agent: &ureq::Agent, url: &str, limit: u64) -> Option<(Vec<u8>, String)> {
    let mut r = agent.get(url).call().ok()?;
    let final_url = r.get_uri().to_string();
    let b = r.body_mut().with_config().limit(limit).read_to_vec().ok()?;
    Some((b, final_url))
}

/// Downloads the best icon for `app`: its catalog `icon` URL, else the icons its homepage
/// declares, else `/favicon.ico`. Returns the image and its type.
pub fn fetch(app: &App) -> Option<(Vec<u8>, &'static str)> {
    USER_AGENTS.iter().find_map(|ua| fetch_with(app, &agent(ua)))
}

fn fetch_with(app: &App, agent: &ureq::Agent) -> Option<(Vec<u8>, &'static str)> {
    let mut tried = Vec::new();
    let mut try_url = |url: &str| -> Option<(Vec<u8>, &'static str)> {
        if tried.iter().any(|t: &String| t == url) || !url.starts_with("https://") {
            return None;
        }
        tried.push(url.to_string());
        let (b, _) = get_bytes(agent, url, MAX_ICON_BYTES)?;
        let mime = sniff(&b)?;
        (b.len() > 64).then_some((b, mime))
    };
    if app.icon.as_deref().is_some_and(|i| i.starts_with("builtin:")) {
        return None;
    }
    if let Some(url) = app.icon.as_deref().filter(|u| u.starts_with("https://")) {
        if let Some(r) = try_url(url) {
            return Some(r);
        }
    }
    let (html, base) = get_bytes(agent, &app.homepage, MAX_HTML_BYTES)?;
    let html = String::from_utf8_lossy(&html);
    for c in parse_icon_links(&html, &base).iter().take(4) {
        if let Some(r) = try_url(&c.url) {
            return Some(r);
        }
    }
    let (origin, _) = split_origin(&base)?;
    try_url(&format!("{origin}/favicon.ico"))
}

/// Icons on disk: `<dir>/<app id>.<ext>`, and `<app id>.none` after a failed lookup.
pub struct IconCache {
    dir: PathBuf,
}

const EXTS: [(&str, &str); 6] = [("png", "image/png"), ("svg", "image/svg+xml"), ("ico", "image/x-icon"), ("jpg", "image/jpeg"), ("webp", "image/webp"), ("gif", "image/gif")];

fn age(p: &Path) -> Option<Duration> {
    SystemTime::now().duration_since(fs::metadata(p).ok()?.modified().ok()?).ok()
}

impl IconCache {
    pub fn new(dir: PathBuf) -> Self {
        IconCache { dir }
    }

    fn safe(id: &str) -> bool {
        !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    }

    /// The cached icon as a data URL, if there is one (even if old).
    pub fn get(&self, id: &str) -> Option<String> {
        if !Self::safe(id) {
            return None;
        }
        EXTS.iter().find_map(|(ext, mime)| {
            let p = self.dir.join(format!("{id}.{ext}"));
            fs::read(&p).ok().filter(|b| sniff(b).is_some()).map(|b| data_url(mime, &b))
        })
    }

    /// Whether it's time to look this icon up (none yet or old, and no recent failure).
    pub fn needs_fetch(&self, id: &str) -> bool {
        if !Self::safe(id) {
            return false;
        }
        let fresh = EXTS.iter().any(|(ext, _)| age(&self.dir.join(format!("{id}.{ext}"))).is_some_and(|a| a < MAX_AGE));
        let failed_recently = age(&self.dir.join(format!("{id}.none"))).is_some_and(|a| a < RETRY_AFTER);
        !fresh && !failed_recently
    }

    pub fn store(&self, id: &str, bytes: &[u8], mime: &str) -> std::io::Result<String> {
        let ext = EXTS.iter().find(|(_, m)| *m == mime).map(|(e, _)| *e).unwrap_or("png");
        for (e, _) in EXTS {
            let _ = fs::remove_file(self.dir.join(format!("{id}.{e}")));
        }
        let _ = fs::remove_file(self.dir.join(format!("{id}.none")));
        crate::fsutil::write_atomic(&self.dir.join(format!("{id}.{ext}")), bytes)?;
        Ok(data_url(mime, bytes))
    }

    pub fn store_failure(&self, id: &str) {
        let _ = fs::create_dir_all(&self.dir);
        let _ = fs::write(self.dir.join(format!("{id}.none")), b"");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_svg_then_largest() {
        let html = r#"<head>
          <link rel="icon" href="/favicon-32.png" sizes="32x32">
          <link rel='apple-touch-icon' href='/apple.png'>
          <LINK REL="shortcut icon" HREF="favicon.ico">
          <link rel="icon" type="image/png" sizes="192x192 512x512" href="//cdn.x.com/i/512.png?v=2&amp;a=1">
          <link rel="mask-icon" href="/mask.svg">
          <link rel="stylesheet" href="/a.css">
          <link rel="icon" href="/logo.svg" type="image/svg+xml">
          <link rel="icon" href="http://insecure.com/i.png" sizes="999x999">
        </head>"#;
        let c = parse_icon_links(html, "https://www.x.com/es/home");
        let urls: Vec<_> = c.iter().map(|c| c.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://www.x.com/logo.svg",
                "https://cdn.x.com/i/512.png?v=2&a=1",
                "https://www.x.com/apple.png",
                "https://www.x.com/favicon-32.png",
                "https://www.x.com/es/favicon.ico"
            ]
        );
    }

    #[test]
    fn sniffs_images_only() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(sniff(&[0, 0, 1, 0, 1, 0]), Some("image/x-icon"));
        assert_eq!(sniff(b"<?xml version='1.0'?><svg xmlns=''></svg>"), Some("image/svg+xml"));
        assert_eq!(sniff(b"<!doctype html><html>"), None);
        assert_eq!(sniff(b"MZ\x90\x00"), None);
    }

    #[test]
    fn cache_round_trip_and_failures() {
        let d = tempfile::tempdir().unwrap();
        let c = IconCache::new(d.path().to_path_buf());
        assert!(c.needs_fetch("vlc"));
        assert!(c.get("vlc").is_none());
        let png = b"\x89PNG\r\n\x1a\nrest-of-png";
        let url = c.store("vlc", png, "image/png").unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        assert_eq!(c.get("vlc"), Some(url));
        assert!(!c.needs_fetch("vlc"));
        c.store_failure("steam");
        assert!(!c.needs_fetch("steam"));
        assert!(!c.needs_fetch("../etc"));
        assert!(c.get("../etc").is_none());
    }

    /// Live: looks up every catalog icon and prints what it found.
    /// `cargo test -p jgrcore -- --ignored live_icons --nocapture`
    #[test]
    #[ignore]
    fn live_icons() {
        let cat = crate::Catalog::bundled().unwrap();
        let out = std::env::var("JGR_ICON_DUMP").ok();
        let mut dump = serde_json::Map::new();
        let mut missing = Vec::new();
        for a in &cat.apps {
            match fetch(a) {
                Some((b, mime)) => {
                    println!("{:<18} {:>7} B  {mime}", a.id, b.len());
                    dump.insert(a.id.clone(), data_url(mime, &b).into());
                }
                None => {
                    println!("{:<18} NONE", a.id);
                    missing.push(a.id.clone());
                }
            }
        }
        if let Some(p) = out {
            fs::write(p, serde_json::to_string(&dump).unwrap()).unwrap();
        }
        println!("missing: {missing:?}");
    }
}
