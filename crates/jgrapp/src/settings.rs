//! Preferences and app folders.
//!
//! Normally everything lives in %LOCALAPPDATA%\JG Reboots. In portable mode (a file named
//! `portable` next to the program, or `--portable`) it lives in `JG Reboots Data` next to the
//! program, so the whole thing can run from a USB stick and carry its profiles, history and
//! package cache from PC to PC.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// "system", "light" or "dark".
    pub theme: String,
    /// "system", "es" or "en".
    pub language: String,
    pub accent: String,
    /// Show apps that are already installed in the catalog (marked), or hide them.
    pub show_installed: bool,
    /// How many batch logs to keep.
    pub keep_logs: usize,
    pub setup_done: bool,
    /// Fetch app icons from the vendors' sites.
    pub load_icons: bool,
    /// Install from the package cache when the app is there.
    pub use_cache: bool,
    /// Write a before/after report for each batch.
    pub reports: bool,
    /// Create a restore point before machine-wide tweaks.
    pub restore_point: bool,
    /// Look for JG Reboots updates at start.
    pub check_updates: bool,
    /// The last version whose "what's new" was shown.
    pub seen_version: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "system".into(),
            language: "system".into(),
            accent: "blue".into(),
            show_installed: true,
            keep_logs: 30,
            setup_done: false,
            load_icons: true,
            use_cache: true,
            reports: true,
            restore_point: true,
            check_updates: true,
            seen_version: String::new(),
        }
    }
}

impl Settings {
    /// Keeps values the UI can't break the app with.
    pub fn sanitized(mut self) -> Self {
        let d = Settings::default();
        if !["system", "light", "dark"].contains(&self.theme.as_str()) {
            self.theme = d.theme;
        }
        if !["system", "es", "en"].contains(&self.language.as_str()) {
            self.language = d.language;
        }
        if !["blue", "purple", "pink", "red", "orange", "yellow", "green", "graphite"].contains(&self.accent.as_str()) {
            self.accent = d.accent;
        }
        self.keep_logs = self.keep_logs.clamp(5, 500);
        self.seen_version = self.seen_version.chars().take(40).collect();
        self
    }
}

pub const PORTABLE_MARKER: &str = "portable";
pub const PORTABLE_DIR: &str = "JG Reboots Data";

pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("jg-reboots.exe"))
}

/// Portable when `--portable` was passed or a `portable` file sits next to the program.
pub fn is_portable() -> bool {
    static P: OnceLock<bool> = OnceLock::new();
    *P.get_or_init(|| std::env::args().any(|a| a == "--portable") || exe_path().parent().is_some_and(|d| d.join(PORTABLE_MARKER).exists()))
}

pub fn data_dir() -> PathBuf {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let d = if is_portable() {
            exe_path().parent().map(|p| p.join(PORTABLE_DIR)).unwrap_or_else(|| PathBuf::from(PORTABLE_DIR))
        } else {
            dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("JG Reboots")
        };
        let _ = fs::create_dir_all(&d);
        d
    })
    .clone()
}

pub fn sub(name: &str) -> PathBuf {
    data_dir().join(name)
}

pub fn logs_dir() -> PathBuf {
    sub("logs")
}
pub fn reports_dir() -> PathBuf {
    sub("reports")
}
pub fn downloads_dir() -> PathBuf {
    sub("downloads")
}
pub fn scratch_dir() -> PathBuf {
    sub("tmp")
}
pub fn icons_dir() -> PathBuf {
    sub("icons")
}
pub fn cache_dir() -> PathBuf {
    sub("cache")
}

fn settings_path() -> PathBuf {
    sub("settings.json")
}

pub fn load() -> Settings {
    fs::read(settings_path()).ok().and_then(|b| serde_json::from_slice::<Settings>(&b).ok()).unwrap_or_default().sanitized()
}

pub fn save(s: &Settings) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(s).map_err(std::io::Error::other)?;
    jgrcore::fsutil::write_atomic(&settings_path(), &bytes)
}

/// Copies this program into `dir` with a `portable` marker next to it.
pub fn make_portable(dir: &Path) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let exe = exe_path();
    let dest = dir.join(exe.file_name().unwrap_or_else(|| std::ffi::OsStr::new("jg-reboots.exe")));
    if dest != exe {
        fs::copy(&exe, &dest)?;
    }
    fs::write(dir.join(PORTABLE_MARKER), "JG Reboots portable: data is kept in the \"JG Reboots Data\" folder next to the program.\r\n")?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_bad_values() {
        let s = Settings { theme: "neon".into(), language: "xx".into(), accent: "<b>".into(), keep_logs: 0, ..Default::default() }.sanitized();
        assert_eq!((s.theme.as_str(), s.language.as_str(), s.accent.as_str(), s.keep_logs), ("system", "system", "blue", 5));
    }

    #[test]
    fn missing_fields_take_defaults() {
        let s: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(s.theme, "dark");
        assert_eq!(s.keep_logs, 30);
        assert!(s.use_cache && s.reports && s.load_icons);
    }

    #[test]
    fn portable_copy() {
        let d = tempfile::tempdir().unwrap();
        let exe = make_portable(d.path()).unwrap();
        assert!(exe.exists());
        assert!(d.path().join(PORTABLE_MARKER).exists());
    }
}
