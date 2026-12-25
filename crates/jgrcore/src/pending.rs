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

/// Takes the pending steps and hands them to `start`. If it can't start them (another batch is
/// running), they are put back and wait in Home; Windows isn't asked again to open the app.
pub fn resume<T, E>(data_dir: &Path, reg: &mut dyn Registry, start: impl FnOnce(Pending) -> Result<T, E>) -> Option<Result<T, E>> {
    let p = load(data_dir)?;
    clear(data_dir, reg);
    let r = start(p.clone());
    if r.is_err() {
        let _ = save(data_dir, &p);
    }
    Some(r)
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

    #[test]
    fn steps_that_could_not_be_carried_on_are_not_lost() {
        let d = tempfile::tempdir().unwrap();
        let mut reg = MemRegistry::default();
        let p = Pending { from_batch: 3, title: None, steps: vec![Step::App { id: "vlc".into() }], saved_ms: 1, restarts: 1 };
        save(d.path(), &p).unwrap();
        assert_eq!(resume(d.path(), &mut reg, |_| Err::<(), _>("busy")), Some(Err("busy")));
        assert_eq!(load(d.path()), Some(p.clone()));
        assert_eq!(resume(d.path(), &mut reg, |x| Ok::<_, ()>(x.steps.len())), Some(Ok(1)));
        assert_eq!(load(d.path()), None);
        assert!(resume(d.path(), &mut reg, |_| Ok::<_, ()>(())).is_none());
    }
}
