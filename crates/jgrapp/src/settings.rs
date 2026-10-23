//! Preferences and app folders. Everything lives under %LOCALAPPDATA%\JG Reboots.

use std::{fs, path::PathBuf};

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
}

impl Default for Settings {
    fn default() -> Self {
        Settings { theme: "system".into(), language: "system".into(), accent: "blue".into(), show_installed: true, keep_logs: 30, setup_done: false }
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
        self
    }
}

pub fn data_dir() -> PathBuf {
    let d = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("JG Reboots");
    let _ = fs::create_dir_all(&d);
    d
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn downloads_dir() -> PathBuf {
    data_dir().join("downloads")
}

pub fn scratch_dir() -> PathBuf {
    data_dir().join("tmp")
}

pub fn profiles_path() -> PathBuf {
    data_dir().join("profiles.json")
}

fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn load() -> Settings {
    fs::read(settings_path()).ok().and_then(|b| serde_json::from_slice::<Settings>(&b).ok()).unwrap_or_default().sanitized()
}

pub fn save(s: &Settings) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(s).map_err(std::io::Error::other)?;
    jgrcore::fsutil::write_atomic(&settings_path(), &bytes)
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
    }
}
