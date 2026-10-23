//! Carrying on after a restart: the steps left are saved to `pending.json` and Windows is
//! asked (RunOnce) to open JG Reboots with `--resume` at the next sign-in.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    registry::{Hive, RegValue, Registry},
    steps::Step,
};

pub const RUN_ONCE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
pub const RUN_ONCE_NAME: &str = "JGReboots";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub from_batch: u64,
    #[serde(default)]
    pub title: Option<String>,
    pub steps: Vec<Step>,
    pub saved_ms: u64,
    /// Restarts already done for this run (a recipe can restart more than once).
    #[serde(default)]
    pub restarts: u32,
}

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join("pending.json")
}

pub fn load(data_dir: &Path) -> Option<Pending> {
    std::fs::read_to_string(path(data_dir)).ok().and_then(|s| serde_json::from_str(&s).ok())
}

pub fn save(data_dir: &Path, p: &Pending) -> std::io::Result<()> {
    crate::fsutil::write_atomic(&path(data_dir), &serde_json::to_vec_pretty(p).map_err(std::io::Error::other)?)
}

pub fn clear(data_dir: &Path, reg: &mut dyn Registry) {
    let _ = std::fs::remove_file(path(data_dir));
    let _ = reg.delete_value(Hive::CurrentUser, RUN_ONCE_KEY, RUN_ONCE_NAME);
}

/// Registers `"<exe>" --resume` to run once at the next sign-in.
pub fn register_run_once(reg: &mut dyn Registry, exe: &Path) -> Result<(), String> {
    reg.set(Hive::CurrentUser, RUN_ONCE_KEY, RUN_ONCE_NAME, &RegValue::String(format!("\"{}\" --resume", exe.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::MemRegistry;

    #[test]
    fn save_load_clear() {
        let d = tempfile::tempdir().unwrap();
        let mut reg = MemRegistry::default();
        let p = Pending { from_batch: 3, title: Some("PC".into()), steps: vec![Step::App { id: "vlc".into() }], saved_ms: 1, restarts: 1 };
        save(d.path(), &p).unwrap();
        register_run_once(&mut reg, Path::new("C:\\Apps\\JG Reboots\\jg-reboots.exe")).unwrap();
        assert_eq!(load(d.path()), Some(p));
        assert_eq!(reg.get(Hive::CurrentUser, RUN_ONCE_KEY, RUN_ONCE_NAME), Some(RegValue::String("\"C:\\Apps\\JG Reboots\\jg-reboots.exe\" --resume".into())));
        clear(d.path(), &mut reg);
        assert_eq!(load(d.path()), None);
        assert_eq!(reg.get(Hive::CurrentUser, RUN_ONCE_KEY, RUN_ONCE_NAME), None);
    }
}
