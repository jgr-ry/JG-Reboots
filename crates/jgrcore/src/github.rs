//! Apps that aren't in winget but publish their Windows installer on GitHub (RustyFiles,
//! Spotifast, YapFast, PCPanel…). The catalog names the official repository and the asset's
//! file name (with `*` for the version); the newest stable release that has it is used.
//!
//! What is checked: the download link is that repository's own release link, the size is the
//! one GitHub lists, and when GitHub publishes the file's SHA-256 (`digest`), it must match.

use std::io::Read;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{
    install::{self, InstallEvent, InstallOutcome, Outcome, Phase},
    queue::CancelToken,
    winget::ErrorKind,
};

#[derive(Debug, Clone, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

/// `owner/name`, as GitHub allows them.
pub fn valid_repo(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let ok = |s: &str| !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) && s != "." && s != "..";
    matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None) if ok(a) && ok(b))
}

/// A file name pattern: letters, digits, `-_.` and `*` (any text). No paths.
pub fn valid_pattern(p: &str) -> bool {
    !p.is_empty() && p.len() <= 120 && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '*')) && !p.starts_with('.')
}

/// Case-insensitive match of `name` against a pattern where `*` stands for any text.
pub fn matches_pattern(pattern: &str, name: &str) -> bool {
    let (p, n) = (pattern.to_ascii_lowercase(), name.to_ascii_lowercase());
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == n;
    }
    let mut rest = n.as_str();
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else { return false };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            let Some(at) = rest.find(part) else { return false };
            rest = &rest[at + part.len()..];
        }
    }
    true
}

/// The newest stable release (not a draft, prerelease or nightly) with a matching asset.
pub fn pick(releases_json: &str, repo: &str, pattern: &str) -> Result<(String, GhAsset), String> {
    let releases: Vec<GhRelease> = serde_json::from_str(releases_json).map_err(|e| format!("GitHub answer: {e}"))?;
    let prefix = format!("https://github.com/{repo}/releases/download/").to_ascii_lowercase();
    for r in releases {
        if r.draft || r.prerelease || r.tag_name.to_ascii_lowercase().contains("nightly") {
            continue;
        }
        if let Some(a) = r.assets.into_iter().find(|a| matches_pattern(pattern, &a.name)) {
            if !a.browser_download_url.to_ascii_lowercase().starts_with(&prefix) {
                return Err(format!("{}: not a download from {repo}", a.name));
            }
            return Ok((r.tag_name, a));
        }
    }
    Err(format!("no stable release of {repo} has {pattern}"))
}

/// Downloads the newest matching installer. Returns its bytes, the asset and a log.
pub fn fetch(repo: &str, pattern: &str, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> Result<(Vec<u8>, GhAsset, String, String), Box<InstallOutcome>> {
    let fail = |k: ErrorKind, cmd: &str, log: String| Box::new(InstallOutcome::failed(k, cmd.to_string(), log));
    events(InstallEvent::Phase(Phase::Preparing));
    events(InstallEvent::Progress(None));
    let agent = install::agent();
    let api = format!("https://api.github.com/repos/{repo}/releases?per_page=20");
    let body = match agent.get(&api).header("Accept", "application/vnd.github+json").call().and_then(|mut r| r.body_mut().read_to_string()) {
        Ok(s) => s,
        Err(e) => return Err(fail(ErrorKind::Network, &api, format!("Reading {api}: {e}\n"))),
    };
    let (tag, asset) = match pick(&body, repo, pattern) {
        Ok(x) => x,
        Err(e) => return Err(fail(ErrorKind::NoApplicableInstaller, &api, format!("{e}\n"))),
    };
    let mut log = format!("{repo} {tag}: {} ({} bytes)\n", asset.name, asset.size);
    events(InstallEvent::Phase(Phase::Downloading));
    let mut data = Vec::with_capacity(asset.size as usize);
    let dl = (|| -> Result<(), String> {
        let mut resp = agent.get(&asset.browser_download_url).call().map_err(|e| e.to_string())?;
        let mut reader = resp.body_mut().with_config().limit(2 << 30).reader();
        let mut buf = [0u8; 64 * 1024];
        loop {
            if cancel.is_cancelled() {
                return Err("cancelled".into());
            }
            let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                return Ok(());
            }
            data.extend_from_slice(&buf[..n]);
            events(InstallEvent::Progress(Some(data.len() as f32 / asset.size.max(1) as f32)));
        }
    })();
    match dl {
        Ok(()) => {}
        Err(_) if cancel.is_cancelled() => {
            return Err(Box::new(InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command: asset.browser_download_url.clone(), output: log }))
        }
        Err(e) => return Err(fail(ErrorKind::Network, &asset.browser_download_url, format!("{log}Download: {e}\n"))),
    }
    events(InstallEvent::Phase(Phase::Verifying));
    if data.len() as u64 != asset.size {
        return Err(fail(ErrorKind::IntegrityCheck, &asset.browser_download_url, format!("{log}Size {} instead of {}\n", data.len(), asset.size)));
    }
    let sha: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    match asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
        Some(want) if !want.eq_ignore_ascii_case(&sha) => {
            return Err(fail(ErrorKind::IntegrityCheck, &asset.browser_download_url, format!("{log}SHA-256 {sha} instead of {want}\n")));
        }
        Some(_) => log.push_str(&format!("SHA-256 checked: {sha}\n")),
        None => log.push_str(&format!("SHA-256 {sha} (GitHub lists none to compare)\n")),
    }
    Ok((data, asset, tag, log))
}

/// The program and arguments that run a downloaded installer silently.
pub fn command_for(path: &str, file_name: &str, args: &[String]) -> (String, Vec<String>) {
    if file_name.to_ascii_lowercase().ends_with(".msi") {
        let mut a = vec!["/i".to_string(), path.to_string()];
        a.extend(args.iter().cloned());
        ("msiexec.exe".into(), a)
    } else {
        (path.to_string(), args.to_vec())
    }
}

/// The installer type the package cache records for it.
pub fn cache_type(file_name: &str) -> &'static str {
    if file_name.to_ascii_lowercase().ends_with(".msi") {
        "msi"
    } else {
        "exe"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        assert!(matches_pattern("Yapfast-*-windows-x64-setup.exe", "Yapfast-0.5.1-windows-x64-setup.exe"));
        assert!(!matches_pattern("Yapfast-*-windows-x64-setup.exe", "Yapfast-0.5.1-windows-x64.zip"));
        assert!(matches_pattern("rustyfiles-win-Setup.exe", "RustyFiles-win-setup.exe"));
        assert!(!matches_pattern("rustyfiles-win-Setup.exe", "rustyfiles-win-arm64-Setup.exe"));
        assert!(matches_pattern("spotifast-v*-x86_64-pc-windows-msvc.msi", "spotifast-v0.18.0-x86_64-pc-windows-msvc.msi"));
        assert!(!matches_pattern("spotifast-v*-x86_64-pc-windows-msvc.msi", "spotifast-v0.18.0-aarch64-pc-windows-msvc.msi"));
        assert!(valid_pattern("PCPanel-*-setup.exe") && !valid_pattern("../x.exe") && !valid_pattern("a/b.exe"));
        assert!(valid_repo("nvdweem/PCPanel") && !valid_repo("a/b/c") && !valid_repo("../x") && !valid_repo("a/.."));
    }

    #[test]
    fn picks_newest_stable_from_the_same_repo() {
        let j = r#"[
          {"tag_name":"v0.6.0-nightly","draft":false,"prerelease":false,"assets":[{"name":"Yapfast-0.6.0-windows-x64-setup.exe","browser_download_url":"https://github.com/yapfast/yapfast/releases/download/v0.6.0-nightly/Yapfast-0.6.0-windows-x64-setup.exe","size":1}]},
          {"tag_name":"v0.5.2","draft":false,"prerelease":true,"assets":[{"name":"Yapfast-0.5.2-windows-x64-setup.exe","browser_download_url":"https://github.com/yapfast/yapfast/releases/download/v0.5.2/x","size":1}]},
          {"tag_name":"v0.5.1","draft":false,"prerelease":false,"assets":[
             {"name":"Yapfast-0.5.1-windows-x64.zip","browser_download_url":"https://github.com/yapfast/yapfast/releases/download/v0.5.1/z","size":1},
             {"name":"Yapfast-0.5.1-windows-x64-setup.exe","browser_download_url":"https://github.com/yapfast/yapfast/releases/download/v0.5.1/Yapfast-0.5.1-windows-x64-setup.exe","size":42,"digest":"sha256:ab"}]}
        ]"#;
        let (tag, a) = pick(j, "yapfast/yapfast", "Yapfast-*-windows-x64-setup.exe").unwrap();
        assert_eq!(tag, "v0.5.1");
        assert_eq!(a.size, 42);
        assert_eq!(a.digest.as_deref(), Some("sha256:ab"));
        let evil = r#"[{"tag_name":"v1","assets":[{"name":"x-setup.exe","browser_download_url":"https://github.com/someone-else/x/releases/download/v1/x-setup.exe","size":1}]}]"#;
        assert!(pick(evil, "yapfast/yapfast", "x-setup.exe").unwrap_err().contains("not a download"));
        assert!(pick("[]", "a/b", "x.exe").is_err());
    }

    #[test]
    fn msi_goes_through_msiexec() {
        let (p, a) = command_for(r"C:\c\s.msi", "s.msi", &["/qn".into(), "/norestart".into()]);
        assert_eq!(p, "msiexec.exe");
        assert_eq!(a, ["/i", r"C:\c\s.msi", "/qn", "/norestart"]);
        let (p, a) = command_for(r"C:\c\y.exe", "y.exe", &["/VERYSILENT".into()]);
        assert_eq!((p.as_str(), a.len()), (r"C:\c\y.exe", 1));
        assert_eq!(cache_type("A.MSI"), "msi");
    }

    /// The catalog's own entry for Astra, end to end without running the installer.
    /// `cargo test -p jgrcore -- --ignored real_astra_download`
    #[test]
    #[ignore]
    fn real_astra_download() {
        let c = crate::Catalog::bundled().unwrap();
        let crate::catalog::Source::GithubRelease { repo, asset, .. } = &c.app("astra").unwrap().source else { panic!("astra is not a GitHub release") };
        let (data, a, tag, log) = fetch(repo, asset, &mut |_| {}, &CancelToken::default()).map_err(|o| o.output).unwrap();
        assert_eq!(data.len() as u64, a.size);
        assert!(tag.starts_with('v') && log.contains("SHA-256 checked"), "{log}");
    }
}
