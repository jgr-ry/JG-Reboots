//! Config backups (`.jgrbackup`, a zip): JG Reboots' own data (profiles, recipes, scripts,
//! settings, which tweaks are on, which apps are installed) plus the settings files of the
//! apps listed in `catalog/configs.json`. Restoring puts files back where they were and keeps
//! anything it would overwrite as `<name>.jgr-bak`. Credentials (stream keys, upload tokens,
//! `.npmrc`) are never copied.

use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

pub const CONFIGS: &str = include_str!("../../../catalog/configs.json");
pub const FORMAT: &str = "jgr-backup";
/// Total size of app files in one backup.
pub const MAX_TOTAL: u64 = 512 << 20;
/// A single file larger than this is skipped (settings are small; this is not a file backup).
pub const MAX_FILE: u64 = 32 << 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigCatalog {
    pub format: String,
    pub version: u32,
    pub apps: Vec<AppConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    /// Catalog app id.
    pub app: String,
    /// The app rewrites its settings when it closes: close it before restoring.
    pub close_first: bool,
    pub items: Vec<ConfigItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ConfigItem {
    File {
        path: String,
    },
    Dir {
        path: String,
        #[serde(default)]
        include: Vec<String>,
        #[serde(default)]
        exclude: Vec<String>,
    },
    /// An HKCU key, saved with `reg export` and put back with `reg import`.
    Registry {
        key: String,
    },
    /// VS Code's extension list (`code --list-extensions`), reinstalled one by one.
    VscodeExtensions,
}

impl ConfigCatalog {
    pub fn bundled() -> Result<Self> {
        let c: ConfigCatalog = serde_json::from_str(CONFIGS).map_err(|e| Error::Catalog(format!("configs: {e}")))?;
        for a in &c.apps {
            for i in &a.items {
                if let ConfigItem::Registry { key } = i {
                    if !key.starts_with("HKCU\\") {
                        return Err(Error::Catalog(format!("configs: {} registry key must be HKCU", a.app)));
                    }
                }
            }
        }
        Ok(c)
    }
}

// ── Paths ───────────────────────────────────────────────────────────────

/// Expands `%APPDATA%`, `%LOCALAPPDATA%`, `%USERPROFILE%` and `%DOCUMENTS%` (the real
/// Documents folder, which may live in OneDrive).
pub fn expand(path: &str, var: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    let rest = path.strip_prefix('%')?;
    let end = rest.find('%')?;
    let base = var(&rest[..end])?;
    let tail = rest[end + 1..].trim_start_matches(['\\', '/']);
    let mut p = base;
    for part in tail.split(['\\', '/']).filter(|s| !s.is_empty()) {
        // Nothing that leaves the folder: "..", "C:" (joining it would drop the folder) or a
        // name of only dots and spaces, which Windows shortens.
        if part.contains(':') || (part != "." && part.trim_end_matches(['.', ' ']).is_empty()) {
            return None;
        }
        p.push(part);
    }
    Some(p)
}

/// The real folders on this PC.
pub fn system_var(name: &str) -> Option<PathBuf> {
    match name {
        "APPDATA" => dirs::config_dir(),
        "LOCALAPPDATA" => dirs::data_local_dir(),
        "USERPROFILE" => dirs::home_dir(),
        "DOCUMENTS" => dirs::document_dir(),
        _ => None,
    }
}

/// `*` matches within one path segment; patterns use `\` or `/`. A pattern without a
/// separator matches the file name in any folder.
pub fn glob_match(pattern: &str, rel: &str) -> bool {
    let p = pattern.replace('\\', "/").to_ascii_lowercase();
    let r = rel.replace('\\', "/").to_ascii_lowercase();
    if !p.contains('/') {
        let name = r.rsplit('/').next().unwrap_or(&r);
        return wildcard(&p, name);
    }
    let ps: Vec<&str> = p.split('/').collect();
    let rs: Vec<&str> = r.split('/').collect();
    ps.len() == rs.len() && ps.iter().zip(&rs).all(|(a, b)| wildcard(a, b))
}

fn wildcard(p: &str, s: &str) -> bool {
    let (pb, sb) = (p.as_bytes(), s.as_bytes());
    let (mut pi, mut si, mut star, mut mark) = (0, 0, None, 0);
    while si < sb.len() {
        if pi < pb.len() && (pb[pi] == sb[si] || pb[pi] == b'?') {
            pi += 1;
            si += 1;
        } else if pi < pb.len() && pb[pi] == b'*' {
            star = Some(pi);
            mark = si;
            pi += 1;
        } else if let Some(st) = star {
            pi = st + 1;
            mark += 1;
            si = mark;
        } else {
            return false;
        }
    }
    while pi < pb.len() && pb[pi] == b'*' {
        pi += 1;
    }
    pi == pb.len()
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, String)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        } else if ft.is_dir() {
            walk(&p, base, out);
        } else if ft.is_file() {
            if let Ok(rel) = p.strip_prefix(base) {
                out.push((p.clone(), rel.to_string_lossy().replace('\\', "/")));
            }
        }
    }
}

/// Files an item covers right now, as (absolute path, path relative to the item root).
pub fn files_of(item: &ConfigItem, var: &dyn Fn(&str) -> Option<PathBuf>) -> Vec<(PathBuf, String)> {
    match item {
        ConfigItem::File { path } => match expand(path, var) {
            Some(p) if p.is_file() => {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                vec![(p, name)]
            }
            _ => vec![],
        },
        ConfigItem::Dir { path, include, exclude } => {
            let Some(root) = expand(path, var).filter(|p| p.is_dir()) else { return vec![] };
            let mut all = Vec::new();
            walk(&root, &root, &mut all);
            all.retain(|(_, rel)| (include.is_empty() || include.iter().any(|g| glob_match(g, rel))) && !exclude.iter().any(|g| glob_match(g, rel)));
            all.sort_by(|a, b| a.1.cmp(&b.1));
            all
        }
        _ => vec![],
    }
}

// ── Manifest ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub created_ms: u64,
    pub computer: String,
    pub app_version: String,
    /// JG Reboots' own data files included (`jgr/<name>`).
    pub own: Vec<String>,
    /// Catalog app ids installed when the backup was made.
    pub installed_apps: Vec<String>,
    /// Tweak ids that were on.
    pub tweaks_on: Vec<String>,
    pub apps: Vec<BackedUpApp>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackedUpApp {
    pub app: String,
    pub close_first: bool,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Entry {
    /// `zip` is the path inside the backup; `target` the original path with its %VAR%.
    #[serde(rename_all = "camelCase")]
    File { target: String, zip: String, size: u64 },
    #[serde(rename_all = "camelCase")]
    Registry { key: String, zip: String },
    #[serde(rename_all = "camelCase")]
    Extensions { list: Vec<String> },
}

/// What to put in a backup besides the app files.
pub struct BackupInput<'a> {
    pub computer: String,
    /// (file name, bytes) of JG Reboots' own data: profiles.json, recipes.json…
    pub own: Vec<(String, Vec<u8>)>,
    pub installed_apps: Vec<String>,
    pub tweaks_on: Vec<String>,
    /// Which apps' settings to include.
    pub apps: Vec<&'a AppConfig>,
}

/// Runs `reg export` (Windows) for one key into a temp file; returns its bytes.
pub type RegExport<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;
/// Runs `code --list-extensions`.
pub type ListExtensions<'a> = &'a dyn Fn() -> Option<Vec<String>>;

/// Writes a backup to `dest`. Returns its manifest.
pub fn create(dest: &Path, input: BackupInput<'_>, var: &dyn Fn(&str) -> Option<PathBuf>, reg_export: RegExport<'_>, list_extensions: ListExtensions<'_>) -> Result<Manifest> {
    let io = |e: std::io::Error| Error::Io(e.to_string());
    let zerr = |e: zip::result::ZipError| Error::Io(e.to_string());
    if let Some(d) = dest.parent() {
        fs::create_dir_all(d).map_err(io)?;
    }
    let tmp = dest.with_extension("part");
    let file = fs::File::create(&tmp).map_err(io)?;
    let mut z = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut m = Manifest {
        format: FORMAT.into(),
        version: 1,
        created_ms: crate::queue::now_ms(),
        computer: input.computer,
        app_version: env!("CARGO_PKG_VERSION").into(),
        own: Vec::new(),
        installed_apps: input.installed_apps,
        tweaks_on: input.tweaks_on,
        apps: Vec::new(),
    };
    for (name, bytes) in &input.own {
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
            continue;
        }
        z.start_file(format!("jgr/{name}"), opts).map_err(zerr)?;
        z.write_all(bytes).map_err(io)?;
        m.own.push(name.clone());
    }
    let mut total = 0u64;
    for app in input.apps {
        let mut b = BackedUpApp { app: app.app.clone(), close_first: app.close_first, entries: Vec::new() };
        for (n, item) in app.items.iter().enumerate() {
            match item {
                ConfigItem::File { path } | ConfigItem::Dir { path, .. } => {
                    let is_dir = matches!(item, ConfigItem::Dir { .. });
                    for (abs, rel) in files_of(item, var) {
                        let size = fs::metadata(&abs).map(|m| m.len()).unwrap_or(0);
                        if size > MAX_FILE || total + size > MAX_TOTAL {
                            continue;
                        }
                        let Ok(bytes) = fs::read(&abs) else { continue };
                        total += size;
                        let zip_path = format!("apps/{}/{n}/{rel}", app.app);
                        z.start_file(&zip_path, opts).map_err(zerr)?;
                        z.write_all(&bytes).map_err(io)?;
                        let target = if is_dir { format!("{}\\{}", path.trim_end_matches('\\'), rel.replace('/', "\\")) } else { path.clone() };
                        b.entries.push(Entry::File { target, zip: zip_path, size });
                    }
                }
                ConfigItem::Registry { key } => {
                    if let Some(bytes) = reg_export(key) {
                        let zip_path = format!("apps/{}/{n}/key.reg", app.app);
                        z.start_file(&zip_path, opts).map_err(zerr)?;
                        z.write_all(&bytes).map_err(io)?;
                        b.entries.push(Entry::Registry { key: key.clone(), zip: zip_path });
                    }
                }
                ConfigItem::VscodeExtensions => {
                    if let Some(list) = list_extensions().filter(|l| !l.is_empty()) {
                        b.entries.push(Entry::Extensions { list });
                    }
                }
            }
        }
        if !b.entries.is_empty() {
            m.apps.push(b);
        }
    }
    z.start_file("manifest.json", opts).map_err(zerr)?;
    z.write_all(&serde_json::to_vec_pretty(&m).map_err(|e| Error::Other(e.to_string()))?).map_err(io)?;
    z.finish().map_err(zerr)?;
    fs::rename(&tmp, dest).map_err(io)?;
    Ok(m)
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<fs::File>> {
    let f = fs::File::open(path).map_err(|e| Error::Io(e.to_string()))?;
    zip::ZipArchive::new(f).map_err(|_| Error::Other("not a JG Reboots backup".into()))
}

fn read_entry(z: &mut zip::ZipArchive<fs::File>, name: &str, limit: u64) -> Result<Vec<u8>> {
    let mut e = z.by_name(name).map_err(|_| Error::Other(format!("{name} is missing from the backup")))?;
    if e.size() > limit {
        return Err(Error::Other(format!("{name} is too big")));
    }
    let mut v = Vec::with_capacity(e.size() as usize);
    e.read_to_end(&mut v).map_err(|e| Error::Io(e.to_string()))?;
    Ok(v)
}

/// Reads a backup's manifest (to show what's inside before restoring).
pub fn read_manifest(path: &Path) -> Result<Manifest> {
    let mut z = open_zip(path)?;
    let m: Manifest = serde_json::from_slice(&read_entry(&mut z, "manifest.json", 4 << 20)?).map_err(|_| Error::Other("not a JG Reboots backup".into()))?;
    if m.format != FORMAT {
        return Err(Error::Other("not a JG Reboots backup".into()));
    }
    if m.version > 1 {
        return Err(Error::Other("made with a newer version".into()));
    }
    Ok(m)
}

/// One of JG Reboots' own files from a backup (profiles.json…).
pub fn read_own(path: &Path, name: &str) -> Result<Vec<u8>> {
    read_entry(&mut open_zip(path)?, &format!("jgr/{name}"), 32 << 20)
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    pub restored: Vec<String>,
    /// Existing files kept aside as `.jgr-bak`.
    pub kept_aside: Vec<String>,
    pub failed: Vec<String>,
    /// Registry files to import (`reg import`), in order.
    pub registry: Vec<PathBuf>,
    /// VS Code extensions to install.
    pub extensions: Vec<String>,
}

/// Whether a backup of `app` could have saved this file: a backup may come from someone
/// else, so what it says about where its files go isn't enough.
fn file_allowed(cat: &ConfigCatalog, app: &str, target: &str) -> bool {
    let norm = |s: &str| s.replace('/', "\\").to_ascii_lowercase();
    let t = norm(target);
    cat.apps.iter().filter(|a| a.app == app).flat_map(|a| &a.items).any(|i| match i {
        ConfigItem::File { path } => norm(path) == t,
        ConfigItem::Dir { path, include, exclude } => t
            .strip_prefix(&format!("{}\\", norm(path).trim_end_matches('\\')))
            .is_some_and(|rel| !rel.is_empty() && (include.is_empty() || include.iter().any(|g| glob_match(g, rel))) && !exclude.iter().any(|g| glob_match(g, rel))),
        _ => false,
    })
}

/// Whether a registry export only holds `key` (one the app is known to use) and what's under it.
fn registry_allowed(cat: &ConfigCatalog, app: &str, key: &str, reg: &[u8]) -> bool {
    let known = cat.apps.iter().filter(|a| a.app == app).flat_map(|a| &a.items).any(|i| matches!(i, ConfigItem::Registry { key: k } if k == key));
    let Some(sub) = key.strip_prefix("HKCU\\").filter(|_| known) else { return false };
    let text = match reg.strip_prefix(&[0xFF, 0xFE]) {
        Some(b) => String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<u16>>()),
        None => String::from_utf8_lossy(reg).into_owned(),
    };
    let root = format!("hkey_current_user\\{}", sub.to_ascii_lowercase());
    let mut lines = text.split(['\r', '\n']).map(str::trim).filter(|l| !l.is_empty());
    lines.next().is_some_and(|l| l.starts_with("Windows Registry Editor Version 5.00") || l == "REGEDIT4")
        && lines.filter_map(|l| l.strip_prefix('[')).all(|l| {
            let k = l.trim_end_matches(']').to_ascii_lowercase();
            k.strip_prefix(&root).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
        })
}

/// Moves a file about to be replaced to `<name>.jgr-bak` (`.jgr-bak2`… when an earlier restore
/// already left one). `None` when it can't be moved.
fn keep_aside(dest: &Path) -> Option<PathBuf> {
    (1..1000)
        .map(|n| {
            let mut aside = dest.as_os_str().to_os_string();
            aside.push(if n == 1 { ".jgr-bak".to_string() } else { format!(".jgr-bak{n}") });
            PathBuf::from(aside)
        })
        .find(|p| !p.exists())
        .filter(|p| fs::rename(dest, p).is_ok())
}

/// Puts back the files of the chosen `apps`. Registry exports are extracted to
/// `scratch` for the caller to import (that needs `reg.exe`).
pub fn restore_files(path: &Path, apps: &[String], var: &dyn Fn(&str) -> Option<PathBuf>, scratch: &Path) -> Result<RestoreReport> {
    let m = read_manifest(path)?;
    let cat = ConfigCatalog::bundled()?;
    let mut z = open_zip(path)?;
    let mut rep = RestoreReport::default();
    for app in m.apps.iter().filter(|a| apps.contains(&a.app)) {
        for e in &app.entries {
            match e {
                Entry::File { target, zip, .. } => {
                    let Some(dest) = expand(target, var).filter(|_| file_allowed(&cat, &app.app, target)) else {
                        rep.failed.push(target.clone());
                        continue;
                    };
                    let bytes = match read_entry(&mut z, zip, MAX_FILE) {
                        Ok(b) => b,
                        Err(_) => {
                            rep.failed.push(target.clone());
                            continue;
                        }
                    };
                    if fs::read(&dest).ok().as_deref() == Some(bytes.as_slice()) {
                        rep.restored.push(target.clone());
                        continue;
                    }
                    let aside = if dest.exists() {
                        let Some(a) = keep_aside(&dest) else {
                            rep.failed.push(target.clone());
                            continue;
                        };
                        Some(a)
                    } else {
                        None
                    };
                    match crate::fsutil::write_atomic(&dest, &bytes) {
                        Ok(()) => {
                            rep.restored.push(target.clone());
                            if aside.is_some() {
                                rep.kept_aside.push(target.clone());
                            }
                        }
                        Err(_) => {
                            // What was there goes back to its place.
                            if let Some(a) = aside {
                                let _ = fs::rename(a, &dest);
                            }
                            rep.failed.push(target.clone());
                        }
                    }
                }
                Entry::Registry { key, zip } => match read_entry(&mut z, zip, 16 << 20) {
                    Ok(bytes) if !registry_allowed(&cat, &app.app, key, &bytes) => rep.failed.push(key.clone()),
                    Ok(bytes) => {
                        let _ = fs::create_dir_all(scratch);
                        let p = scratch.join(format!("{}-{}.reg", app.app, rep.registry.len()));
                        if fs::write(&p, bytes).is_ok() {
                            rep.registry.push(p);
                            rep.restored.push(key.clone());
                        } else {
                            rep.failed.push(key.clone());
                        }
                    }
                    Err(_) => rep.failed.push(key.clone()),
                },
                Entry::Extensions { list } => rep.extensions.extend(list.iter().filter(|x| valid_extension_id(x)).cloned()),
            }
        }
    }
    Ok(rep)
}

/// `publisher.name`, nothing that could be read as a command-line option.
pub fn valid_extension_id(s: &str) -> bool {
    s.contains('.') && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Size of each app's settings right now (for the backup screen).
pub fn sizes(cat: &ConfigCatalog, var: &dyn Fn(&str) -> Option<PathBuf>) -> BTreeMap<String, (usize, u64)> {
    cat.apps
        .iter()
        .map(|a| {
            let files: Vec<_> = a.items.iter().flat_map(|i| files_of(i, var)).collect();
            let size = files.iter().map(|(p, _)| fs::metadata(p).map(|m| m.len()).unwrap_or(0)).sum();
            (a.app.clone(), (files.len(), size))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs() {
        assert!(glob_match("*settings.json", "FancyZones/settings.json"));
        assert!(glob_match("*settings.json", "settings.json"));
        assert!(!glob_match("*settings.json", "settings.json.bak"));
        assert!(glob_match("FancyZones\\*.json", "FancyZones/custom-layouts.json"));
        assert!(!glob_match("FancyZones\\*.json", "Other/custom-layouts.json"));
        assert!(glob_match("service.json", "Untitled/service.json"));
        assert!(glob_match("*.bak", "a/b/c.json.bak"));
    }

    #[test]
    fn expand_refuses_escapes() {
        let var = |n: &str| (n == "APPDATA").then(|| PathBuf::from("/home/u/AppData/Roaming"));
        assert_eq!(expand("%APPDATA%\\Code\\User\\settings.json", &var), Some(PathBuf::from("/home/u/AppData/Roaming/Code/User/settings.json")));
        assert_eq!(expand("%APPDATA%\\..\\x", &var), None);
        assert_eq!(expand("%NOPE%\\x", &var), None);
        assert_eq!(expand("C:\\x", &var), None);
    }

    #[test]
    fn bundled_configs_parse() {
        let c = ConfigCatalog::bundled().unwrap();
        let cat = crate::Catalog::bundled().unwrap();
        for a in &c.apps {
            assert!(cat.app(&a.app).is_some(), "configs.json: unknown app {}", a.app);
        }
    }

    #[test]
    fn backup_and_restore_round_trip() {
        let home = tempfile::tempdir().unwrap();
        let appdata = home.path().join("Roaming");
        let var = |n: &str| match n {
            "APPDATA" => Some(appdata.clone()),
            "USERPROFILE" => Some(home.path().to_path_buf()),
            _ => None,
        };
        fs::create_dir_all(appdata.join("obs-studio/basic/profiles/Main")).unwrap();
        fs::write(appdata.join("obs-studio/basic/profiles/Main/basic.ini"), "[Video]\nFPS=60").unwrap();
        fs::write(appdata.join("obs-studio/basic/profiles/Main/service.json"), "{\"key\":\"SECRET\"}").unwrap();
        fs::write(home.path().join(".gitconfig"), "[user]\n\tname = Jose").unwrap();
        let cat = ConfigCatalog::bundled().unwrap();
        let apps: Vec<&AppConfig> = cat.apps.iter().filter(|a| a.app == "obs" || a.app == "git" || a.app == "7zip" || a.app == "vscode").collect();
        let dest = home.path().join("out/backup.jgrbackup");
        let m = create(
            &dest,
            BackupInput { computer: "PC".into(), own: vec![("profiles.json".into(), b"{}".to_vec())], installed_apps: vec!["git".into()], tweaks_on: vec![], apps },
            &var,
            &|k| (k == "HKCU\\Software\\7-Zip").then(|| b"Windows Registry Editor Version 5.00".to_vec()),
            &|| Some(vec!["ms-python.python".into(), "--evil".into()]),
        )
        .unwrap();
        let names: Vec<_> = m.apps.iter().map(|a| a.app.as_str()).collect();
        assert_eq!(names, ["vscode", "git", "obs", "7zip"]);
        let obs = &m.apps[2];
        assert!(obs.entries.iter().all(|e| !matches!(e, Entry::File { target, .. } if target.contains("service.json"))), "credentials must stay out");
        assert_eq!(read_manifest(&dest).unwrap(), m);
        assert_eq!(read_own(&dest, "profiles.json").unwrap(), b"{}");

        // New PC: different gitconfig already there.
        fs::write(home.path().join(".gitconfig"), "new").unwrap();
        fs::remove_dir_all(appdata.join("obs-studio")).unwrap();
        let scratch = home.path().join("scratch");
        let rep = restore_files(&dest, &["git".into(), "obs".into(), "7zip".into(), "vscode".into()], &var, &scratch).unwrap();
        assert!(rep.failed.is_empty(), "{rep:?}");
        assert_eq!(fs::read_to_string(home.path().join(".gitconfig")).unwrap(), "[user]\n\tname = Jose");
        assert_eq!(fs::read_to_string(home.path().join(".gitconfig.jgr-bak")).unwrap(), "new");
        assert!(appdata.join("obs-studio/basic/profiles/Main/basic.ini").exists());
        assert_eq!(rep.registry.len(), 1);
        assert_eq!(rep.extensions, ["ms-python.python"]);
    }

    #[test]
    fn rejects_other_zips() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x.zip");
        let mut z = zip::ZipWriter::new(fs::File::create(&p).unwrap());
        z.start_file("manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"{\"format\":\"other\"}").unwrap();
        z.finish().unwrap();
        assert!(read_manifest(&p).is_err());
        fs::write(d.path().join("y.jgrbackup"), "nope").unwrap();
        assert!(read_manifest(&d.path().join("y.jgrbackup")).is_err());
    }

    /// A one-app backup whose manifest and files are whatever the test says.
    fn crafted(dir: &Path, app: &str, entries: Vec<Entry>, files: &[(&str, &[u8])]) -> PathBuf {
        let p = dir.join("crafted.jgrbackup");
        let m = Manifest { format: FORMAT.into(), version: 1, apps: vec![BackedUpApp { app: app.into(), close_first: false, entries }], ..Default::default() };
        let mut z = zip::ZipWriter::new(fs::File::create(&p).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("manifest.json", o).unwrap();
        z.write_all(&serde_json::to_vec(&m).unwrap()).unwrap();
        for (n, b) in files {
            z.start_file(*n, o).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
        p
    }

    fn file(target: &str) -> Entry {
        Entry::File { target: target.into(), zip: "x".into(), size: 1 }
    }

    #[test]
    fn expand_refuses_a_drive_in_the_middle() {
        let var = |n: &str| (n == "APPDATA").then(|| PathBuf::from("base"));
        for bad in [r"%APPDATA%\C:\other\x", r"%APPDATA%\D:", r"%APPDATA%\a.txt:hidden", r"%APPDATA%\.. \x", r"%APPDATA%\...\x"] {
            assert_eq!(expand(bad, &var), None, "{bad}");
        }
        assert!(expand(r"%APPDATA%\.config\git\config", &var).is_some());
    }

    #[test]
    fn restore_only_writes_what_the_app_really_has() {
        let home = tempfile::tempdir().unwrap();
        let var = |_: &str| Some(home.path().to_path_buf());
        let scratch = home.path().join("scratch");
        let p = crafted(home.path(), "git", vec![file(r"%APPDATA%\Other\x.txt"), file(r"%USERPROFILE%\.gitconfig")], &[("x", b"new")]);
        let rep = restore_files(&p, &["git".into()], &var, &scratch).unwrap();
        assert_eq!(rep.failed, [r"%APPDATA%\Other\x.txt"]);
        assert_eq!(rep.restored, [r"%USERPROFILE%\.gitconfig"]);
        assert!(!home.path().join("Other").exists());
        // Folders only take the files a backup would have saved.
        let profile = r"%APPDATA%\obs-studio\basic\profiles\Main";
        let p = crafted(home.path(), "obs", vec![file(&format!(r"{profile}\service.json")), file(&format!(r"{profile}\basic.ini"))], &[("x", b"new")]);
        let rep = restore_files(&p, &["obs".into()], &var, &scratch).unwrap();
        assert_eq!((rep.failed.len(), rep.restored.len()), (1, 1), "{rep:?}");
    }

    #[test]
    fn restore_only_takes_the_apps_own_registry_key() {
        let home = tempfile::tempdir().unwrap();
        let var = |_: &str| Some(home.path().to_path_buf());
        let utf16 = |s: &str| [0xFF, 0xFE].into_iter().chain(s.encode_utf16().flat_map(|u| u.to_le_bytes())).collect::<Vec<u8>>();
        let run = |key: &str, reg: &str| {
            let e = Entry::Registry { key: key.into(), zip: "x".into() };
            let p = crafted(home.path(), "7zip", vec![e], &[("x", &utf16(reg))]);
            restore_files(&p, &["7zip".into()], &var, &home.path().join("scratch")).unwrap()
        };
        const KEY: &str = r"HKCU\Software\7-Zip";
        let good = "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\7-Zip]\r\n\"Lang\"=\"es\"\r\n\r\n[HKEY_CURRENT_USER\\Software\\7-Zip\\FM]\r\n\"A\"=dword:00000000\r\n";
        assert_eq!(run(KEY, good).registry.len(), 1);
        for bad in ["[HKEY_CURRENT_USER\\Software\\Other]\r\n\"x\"=\"y\"\r\n", "  [-HKEY_CURRENT_USER\\Software\\Other]\r\n", "[HKEY_CURRENT_USER\\Software\\7-Zip-other]\r\n"] {
            let rep = run(KEY, &format!("{good}{bad}"));
            assert!(rep.registry.is_empty() && rep.failed.len() == 1, "{bad}: {rep:?}");
        }
        assert!(run(r"HKCU\Software\Other", good).registry.is_empty());
    }

    #[test]
    fn restoring_twice_keeps_the_first_file_too() {
        let home = tempfile::tempdir().unwrap();
        let var = |_: &str| Some(home.path().to_path_buf());
        let p = crafted(home.path(), "git", vec![file(r"%USERPROFILE%\.gitconfig")], &[("x", b"from backup")]);
        let cfg = home.path().join(".gitconfig");
        for mine in ["mine 1", "mine 2"] {
            fs::write(&cfg, mine).unwrap();
            restore_files(&p, &["git".into()], &var, home.path()).unwrap();
        }
        assert_eq!(fs::read_to_string(home.path().join(".gitconfig.jgr-bak")).unwrap(), "mine 1");
        assert_eq!(fs::read_to_string(home.path().join(".gitconfig.jgr-bak2")).unwrap(), "mine 2");
    }

    #[test]
    fn a_failed_restore_leaves_the_file_where_it_was() {
        let home = tempfile::tempdir().unwrap();
        let var = |_: &str| Some(home.path().to_path_buf());
        let p = crafted(home.path(), "git", vec![file(r"%USERPROFILE%\.gitconfig")], &[("x", b"from backup")]);
        let cfg = home.path().join(".gitconfig");
        fs::write(&cfg, "mine").unwrap();
        // The new file can't be written: a folder is in the way of its temporary file.
        fs::create_dir(home.path().join(".gitconfig.tmp")).unwrap();
        let rep = restore_files(&p, &["git".into()], &var, home.path()).unwrap();
        assert_eq!(rep.failed.len(), 1);
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "mine");
        assert!(rep.kept_aside.is_empty());
    }
}
