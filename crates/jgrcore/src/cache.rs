//! Local package cache: installers downloaded ahead of time (`winget download`, or the checked
//! installers of Astra and Astra Zip), so a profile can be installed later without internet,
//! from a USB stick in portable mode for instance.
//!
//! Each app gets a folder `<cache>/<app id>/` with the installer and, for winget packages,
//! the manifest winget saved next to it. `index.json` records the file, its SHA-256 (checked
//! again before running) and the silent switches to use.

use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheEntry {
    pub app_id: String,
    pub version: String,
    /// File name inside the app's folder.
    pub file: String,
    pub sha256: String,
    pub size: u64,
    /// "msi", "wix", "burn", "nullsoft", "inno", "exe", "msix", "appx", "tauri".
    pub installer_type: String,
    /// Extra switches from the manifest (Silent or Custom).
    pub switches: Vec<String>,
    pub downloaded_ms: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    apps: BTreeMap<String, CacheEntry>,
}

pub struct Cache {
    pub dir: PathBuf,
    index: Index,
}

pub fn sha256_file(p: &Path) -> std::io::Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

impl Cache {
    pub fn open(dir: PathBuf) -> Self {
        let index = fs::read_to_string(dir.join("index.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Index { version: 1, ..Default::default() });
        Cache { dir, index }
    }

    fn save(&self) -> Result<()> {
        let json = serde_json::to_vec_pretty(&self.index).map_err(|e| Error::Other(e.to_string()))?;
        crate::fsutil::write_atomic(&self.dir.join("index.json"), &json)?;
        Ok(())
    }

    pub fn entries(&self) -> Vec<CacheEntry> {
        self.index.apps.values().cloned().collect()
    }

    pub fn get(&self, app_id: &str) -> Option<&CacheEntry> {
        self.index.apps.get(app_id)
    }

    pub fn app_dir(&self, app_id: &str) -> PathBuf {
        self.dir.join(app_id)
    }

    /// The installer to run, if its file is still there and unchanged.
    pub fn verified_file(&self, app_id: &str) -> Option<(PathBuf, CacheEntry)> {
        let e = self.get(app_id)?;
        let p = self.app_dir(app_id).join(&e.file);
        (sha256_file(&p).ok()? == e.sha256).then(|| (p, e.clone()))
    }

    pub fn put(&mut self, e: CacheEntry) -> Result<()> {
        self.index.apps.insert(e.app_id.clone(), e);
        self.save()
    }

    pub fn remove(&mut self, app_id: &str) -> Result<()> {
        if !app_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(Error::Other("bad id".into()));
        }
        self.index.apps.remove(app_id);
        let _ = fs::remove_dir_all(self.app_dir(app_id));
        self.save()
    }

    pub fn clear(&mut self) -> Result<()> {
        for id in self.index.apps.keys().cloned().collect::<Vec<_>>() {
            let _ = fs::remove_dir_all(self.app_dir(&id));
        }
        self.index.apps.clear();
        self.save()
    }

    pub fn total_size(&self) -> u64 {
        self.index.apps.values().map(|e| e.size).sum()
    }

    /// Where the installer there was waits while a newer one downloads.
    fn previous_dir(&self, app_id: &str) -> PathBuf {
        self.dir.join(format!("{app_id}.previous"))
    }

    /// An empty folder to download `app_id` into. The installer there was is set aside until
    /// [`Cache::end`]: a download that fails must not leave the PC without it.
    pub fn begin(&self, app_id: &str) -> std::io::Result<PathBuf> {
        let (dir, previous) = (self.app_dir(app_id), self.previous_dir(app_id));
        if self.verified_file(app_id).is_some() {
            let _ = fs::remove_dir_all(&previous);
            fs::rename(&dir, &previous)?;
        }
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// The download into [`Cache::begin`]'s folder ended.
    pub fn end(&self, app_id: &str, ok: bool) {
        let (dir, previous) = (self.app_dir(app_id), self.previous_dir(app_id));
        if ok {
            let _ = fs::remove_dir_all(&previous);
        } else if previous.is_dir() {
            let _ = fs::remove_dir_all(&dir);
            let _ = fs::rename(&previous, &dir);
        }
    }

    /// After `winget download` into `app_dir`: finds the installer and its manifest and
    /// records the entry.
    pub fn record_winget_download(&mut self, app_id: &str) -> Result<CacheEntry> {
        let dir = self.app_dir(app_id);
        let mut yaml = None;
        let mut installer = None;
        for e in fs::read_dir(&dir).map_err(|e| Error::Io(e.to_string()))?.flatten() {
            let p = e.path();
            let ext = p.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if ext == "yaml" || ext == "yml" {
                yaml = Some(p);
            } else if p.is_file() && ["exe", "msi", "msix", "msixbundle", "appx", "appxbundle"].contains(&ext.as_str()) {
                installer = Some(p);
            }
        }
        let installer = installer.ok_or_else(|| Error::Other("winget saved no installer (zip and portable packages can't be cached)".into()))?;
        let m = yaml.and_then(|y| fs::read_to_string(y).ok()).map(|s| parse_manifest(&s)).unwrap_or_default();
        let ext = installer.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let installer_type = m.installer_type.clone().unwrap_or_else(|| if ext == "msi" { "msi".into() } else { ext.clone() });
        let e = CacheEntry {
            app_id: app_id.into(),
            version: m.version.unwrap_or_default(),
            file: installer.file_name().unwrap().to_string_lossy().into_owned(),
            sha256: sha256_file(&installer).map_err(|e| Error::Io(e.to_string()))?,
            size: fs::metadata(&installer).map(|x| x.len()).unwrap_or(0),
            installer_type,
            switches: m.switches,
            downloaded_ms: crate::queue::now_ms(),
        };
        self.put(e.clone())?;
        Ok(e)
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct ManifestInfo {
    pub version: Option<String>,
    pub installer_type: Option<String>,
    /// Silent switches (replace the defaults) followed by Custom ones (added).
    pub switches: Vec<String>,
    pub silent_replaces_default: bool,
}

/// Reads the few fields we need from a winget manifest (YAML) without a YAML library: the
/// keys are unique enough in a downloaded single-installer manifest.
pub fn parse_manifest(yaml: &str) -> ManifestInfo {
    let mut m = ManifestInfo::default();
    let val = |l: &str| -> String {
        let v = l.split_once(':').map(|x| x.1).unwrap_or("").trim();
        let v = v.split(" #").next().unwrap_or(v).trim();
        v.trim_matches(|c| c == '"' || c == '\'').to_string()
    };
    let mut silent = None;
    let mut custom = None;
    for raw in yaml.lines() {
        let l = raw.trim_start().trim_start_matches("- ");
        if l.starts_with("PackageVersion:") && m.version.is_none() {
            m.version = Some(val(l));
        } else if l.starts_with("InstallerType:") && m.installer_type.is_none() {
            m.installer_type = Some(val(l).to_ascii_lowercase());
        } else if l.starts_with("Silent:") && silent.is_none() {
            silent = Some(val(l));
        } else if l.starts_with("Custom:") && custom.is_none() {
            custom = Some(val(l));
        }
    }
    if let Some(s) = silent.filter(|s| !s.is_empty()) {
        m.switches.extend(split_args(&s));
        m.silent_replaces_default = true;
    }
    if let Some(c) = custom.filter(|s| !s.is_empty()) {
        m.switches.extend(split_args(&c));
    }
    m
}

/// Splits switches on spaces, keeping "quoted values" together.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut q = false;
    for c in s.chars() {
        match c {
            '"' => q = !q,
            ' ' if !q => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The program and arguments that install a cached file silently, the way winget would.
/// None when the type can't be installed offline.
pub fn install_command(file: &Path, e: &CacheEntry) -> Option<(String, Vec<String>)> {
    let f = file.display().to_string();
    let defaults: &[&str] = match e.installer_type.as_str() {
        "msi" | "wix" => &["/quiet", "/norestart"],
        "burn" => &["/quiet", "/norestart"],
        "nullsoft" | "tauri" => &["/S"],
        "inno" => &["/SP-", "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"],
        "exe" => &[],
        "msix" | "appx" => {
            let p = crate::programs::ps_quote(&f);
            return Some(("powershell.exe".into(), vec!["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), format!("Add-AppxPackage -Path {p}")]));
        }
        _ => return None,
    };
    // A plain exe without silent switches in its manifest would open its wizard.
    if e.installer_type == "exe" && e.switches.is_empty() {
        return None;
    }
    let mut args: Vec<String> = if e.switches.is_empty() || e.installer_type == "tauri" { defaults.iter().map(|s| s.to_string()).collect() } else { Vec::new() };
    args.extend(e.switches.iter().cloned());
    if matches!(e.installer_type.as_str(), "msi" | "wix") {
        let mut a = vec!["/i".to_string(), f];
        if !args.iter().any(|x| x.eq_ignore_ascii_case("/quiet") || x.eq_ignore_ascii_case("/qn")) {
            a.push("/quiet".into());
        }
        a.extend(args);
        return Some(("msiexec.exe".into(), a));
    }
    Some((f, args))
}

/// `winget download` arguments for one package into `dir`.
pub fn download_args(winget_id: &str, dir: &Path) -> Vec<String> {
    download_args_with(winget_id, None, dir)
}

/// [`download_args`] for a specific installer type.
pub fn download_args_with(winget_id: &str, installer_type: Option<&str>, dir: &Path) -> Vec<String> {
    let mut a: Vec<String> = [
        "download",
        "--id",
        winget_id,
        "--exact",
        "--source",
        "winget",
        "--download-directory",
        &dir.display().to_string(),
        "--accept-package-agreements",
        "--accept-source-agreements",
        "--disable-interactivity",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    if let Some(t) = installer_type {
        a.push("--installer-type".into());
        a.push(t.into());
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    const YAML: &str = r#"# Created with WinGet
PackageIdentifier: VideoLAN.VLC
PackageVersion: 3.0.24
PackageLocale: en-US
Installers:
- Architecture: x64
  InstallerType: nullsoft
  Scope: machine
  InstallerSwitches:
    Silent: /S /L=1033   # quiet
    Custom: "/NCRC"
  InstallerUrl: https://get.videolan.org/vlc/3.0.24/win64/vlc-3.0.24-win64.exe
ManifestType: singleton
"#;

    #[test]
    fn reads_manifest_fields() {
        let m = parse_manifest(YAML);
        assert_eq!(m.version.as_deref(), Some("3.0.24"));
        assert_eq!(m.installer_type.as_deref(), Some("nullsoft"));
        assert_eq!(m.switches, ["/S", "/L=1033", "/NCRC"]);
    }

    #[test]
    fn install_commands_per_type() {
        let e = |t: &str, sw: &[&str]| CacheEntry {
            app_id: "x".into(),
            version: "1".into(),
            file: "f".into(),
            sha256: String::new(),
            size: 0,
            installer_type: t.into(),
            switches: sw.iter().map(|s| s.to_string()).collect(),
            downloaded_ms: 0,
        };
        let f = Path::new("C:\\c\\x\\setup.exe");
        assert_eq!(install_command(f, &e("inno", &[])).unwrap().1, ["/SP-", "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
        assert_eq!(install_command(f, &e("nullsoft", &["/S", "/NCRC"])).unwrap().1, ["/S", "/NCRC"]);
        let (p, a) = install_command(Path::new("C:\\c\\x\\a.msi"), &e("wix", &[])).unwrap();
        assert_eq!(p, "msiexec.exe");
        assert_eq!(a, ["/i", "C:\\c\\x\\a.msi", "/quiet", "/norestart"]);
        assert!(install_command(f, &e("exe", &[])).is_none());
        assert!(install_command(f, &e("zip", &[])).is_none());
        assert_eq!(install_command(f, &e("tauri", &[])).unwrap().1, ["/S"]);
        assert_eq!(split_args("/a \"b c\" d"), ["/a", "b c", "d"]);
    }

    #[test]
    fn records_and_verifies_downloads() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Cache::open(d.path().to_path_buf());
        let dir = c.app_dir("vlc");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("VideoLAN.VLC_3.0.24.yaml"), YAML).unwrap();
        fs::write(dir.join("vlc-setup.exe"), b"MZ fake installer").unwrap();
        let e = c.record_winget_download("vlc").unwrap();
        assert_eq!((e.version.as_str(), e.installer_type.as_str(), e.file.as_str()), ("3.0.24", "nullsoft", "vlc-setup.exe"));
        let c2 = Cache::open(d.path().to_path_buf());
        assert!(c2.verified_file("vlc").is_some());
        fs::write(dir.join("vlc-setup.exe"), b"tampered").unwrap();
        assert!(c2.verified_file("vlc").is_none(), "a changed file is never run");
        let mut c3 = Cache::open(d.path().to_path_buf());
        c3.remove("vlc").unwrap();
        assert!(!dir.exists());
        assert!(c3.remove("../x").is_err());
    }

    #[test]
    fn a_failed_download_keeps_the_installer_there_was() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Cache::open(d.path().join("cache"));
        let save = |c: &mut Cache, body: &str| {
            let dir = c.begin("vlc").unwrap();
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
            fs::write(dir.join("vlc.msi"), body).unwrap();
            c.record_winget_download("vlc").unwrap();
            c.end("vlc", true);
        };
        save(&mut c, "one");
        // Again, without internet: half a file and an error.
        let dir = c.begin("vlc").unwrap();
        fs::write(dir.join("vlc.msi"), "ha").unwrap();
        c.end("vlc", false);
        let (file, _) = c.verified_file("vlc").expect("the installer there was");
        assert_eq!(fs::read_to_string(file).unwrap(), "one");
        // The app was closed halfway: the next download still has something to go back to.
        c.begin("vlc").unwrap();
        c.begin("vlc").unwrap();
        c.end("vlc", false);
        assert!(c.verified_file("vlc").is_some());
        save(&mut c, "two");
        assert_eq!(fs::read_to_string(c.verified_file("vlc").unwrap().0).unwrap(), "two");
        assert_eq!(fs::read_dir(d.path().join("cache")).unwrap().count(), 2, "vlc and index.json, no leftovers");
    }

    #[test]
    fn a_store_package_in_a_folder_with_a_typographic_quote_is_quoted() {
        let e = CacheEntry {
            app_id: "a".into(),
            version: "1".into(),
            file: "a.msix".into(),
            sha256: String::new(),
            size: 0,
            installer_type: "msix".into(),
            switches: Vec::new(),
            downloaded_ms: 0,
        };
        let (_, args) = install_command(Path::new("C:\\Joe\u{2019}s\\a.msix"), &e).unwrap();
        assert_eq!(args.last().unwrap(), "Add-AppxPackage -Path 'C:\\Joe\u{2019}\u{2019}s\\a.msix'");
    }
}
