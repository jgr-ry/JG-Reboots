//! The error log: one plain-text file per batch, readable by a person and easy to attach
//! to a bug report. It holds, for every app, what was run, how it ended and winget's output.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    install::{InstallOutcome, Outcome},
    queue::{Batch, BatchItem, ItemStatus},
    steps::Task,
};

pub struct BatchLog {
    file: Option<fs::File>,
    path: Option<PathBuf>,
}

/// Local time if the OS gives us the offset, UTC otherwise.
pub fn timestamp(fmt: &[time::format_description::FormatItem<'_>]) -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    now.format(fmt).unwrap_or_default()
}

const FILE_TS: &[time::format_description::FormatItem<'_>] = time::macros::format_description!("[year]-[month]-[day]_[hour][minute][second]");
const LINE_TS: &[time::format_description::FormatItem<'_>] = time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");

impl BatchLog {
    /// Creates `<dir>/<date>_<id>.log`.
    pub fn create(dir: &Path, batch_id: u64) -> std::io::Result<Self> {
        fs::create_dir_all(dir)?;
        let path = dir.join(format!("{}_{batch_id}.log", timestamp(FILE_TS)));
        let file = fs::File::create(&path)?;
        Ok(BatchLog { file: Some(file), path: Some(path) })
    }

    /// A log that writes nothing (if the log folder can't be created, installing still works).
    pub fn disabled() -> Self {
        BatchLog { file: None, path: None }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    fn write(&mut self, s: &str) {
        if let Some(f) = &mut self.file {
            let _ = f.write_all(s.as_bytes());
            let _ = f.flush();
        }
    }

    /// Free text (a section the queue wants in the log).
    pub fn note(&mut self, s: &str) {
        self.write(s);
    }

    pub fn start(&mut self, apps: &[Task]) {
        let mut s = format!("JG Reboots {} · {}\n{} · {} steps\n\n", env!("CARGO_PKG_VERSION"), timestamp(LINE_TS), os_line(), apps.len());
        for (i, a) in apps.iter().enumerate() {
            s.push_str(&format!("  {:>2}. {} ({})\n", i + 1, a.name, a.detail));
        }
        s.push('\n');
        self.write(&s);
    }

    pub fn item(&mut self, app: &Task, item: &BatchItem, r: &InstallOutcome, took: Duration) {
        let verdict = match &r.outcome {
            Outcome::Installed => "INSTALLED".to_string(),
            Outcome::InstalledRebootPending => "INSTALLED (restart needed)".to_string(),
            Outcome::AlreadyInstalled => "ALREADY INSTALLED".to_string(),
            Outcome::Cancelled => "CANCELLED".to_string(),
            Outcome::Failed(k) => format!("FAILED ({k:?})"),
        };
        let mut s = format!("── {} · {} · {:.1} s ──\n", app.name, verdict, took.as_secs_f32());
        s.push_str(&format!("$ {}\n", r.command));
        if let Some(c) = &item.code {
            s.push_str(&format!("winget exit code: {c}\n"));
        }
        if let Some(c) = item.installer_code {
            s.push_str(&format!("installer exit code: {c}\n"));
        }
        let out = r.output.trim_end();
        if !out.is_empty() {
            for line in out.lines() {
                s.push_str("  | ");
                s.push_str(line);
                s.push('\n');
            }
        }
        s.push('\n');
        self.write(&s);
    }

    pub fn finish(&mut self, b: &Batch) {
        let count = |f: fn(ItemStatus) -> bool| b.items.iter().filter(|i| f(i.status)).count();
        let ok = count(ItemStatus::is_success);
        let failed = count(|s| s == ItemStatus::Failed);
        let cancelled = count(|s| s == ItemStatus::Cancelled);
        let mut s = format!("== Summary · {} ==\n{ok} ok · {failed} failed · {cancelled} cancelled\n", timestamp(LINE_TS));
        for i in b.items.iter().filter(|i| !i.status.is_success()) {
            s.push_str(&format!("  ✗ {}: {:?}{}\n", i.name, i.error, i.code.as_ref().map(|c| format!(" ({c})")).unwrap_or_default()));
        }
        self.write(&s);
    }
}

fn os_line() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Log files in `dir`, newest first.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "log")).collect()).unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

/// Keeps the newest `keep` logs and deletes the rest.
pub fn prune(dir: &Path, keep: usize) {
    prune_ext(dir, "log", keep)
}

/// Keeps the newest `keep` files with extension `ext` (names start with the date).
pub fn prune_ext(dir: &Path, ext: &str, keep: usize) {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == ext)).collect()).unwrap_or_default();
    v.sort();
    v.reverse();
    for p in v.into_iter().skip(keep) {
        let _ = fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prune_keeps_the_newest() {
        let d = tempfile::tempdir().unwrap();
        for n in ["2026-01-01_000000_1.log", "2026-02-01_000000_2.log", "2026-03-01_000000_3.log", "notes.txt"] {
            fs::write(d.path().join(n), "x").unwrap();
        }
        prune(d.path(), 2);
        let left: Vec<_> = list(d.path()).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(left, ["2026-03-01_000000_3.log", "2026-02-01_000000_2.log"]);
        assert!(d.path().join("notes.txt").exists());
    }
}
