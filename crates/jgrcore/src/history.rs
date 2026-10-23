//! History per computer: every batch, on which PC it ran, how it went. In portable mode
//! the data folder travels on the USB stick, so one history covers every PC it was used on.

use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    queue::{Batch, BatchState, ItemStatus},
    registry::{Hive, RegValue, Registry},
    winget::ErrorKind,
    Error, Result,
};

pub const MAX_PER_PC: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Computer {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub os: String,
    pub first_seen_ms: u64,
    pub last_seen_ms: u64,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub batch_id: u64,
    #[serde(default)]
    pub title: Option<String>,
    pub started_ms: u64,
    pub finished_ms: Option<u64>,
    pub state: BatchState,
    pub ok: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub items: Vec<EntryItem>,
    pub log_path: Option<String>,
    pub report_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryItem {
    pub kind: String,
    pub ref_id: String,
    pub name: String,
    pub status: ItemStatus,
    pub error: Option<ErrorKind>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    version: u32,
    computers: BTreeMap<String, Computer>,
}

/// This PC's stable id: Windows' MachineGuid (survives renames), else the computer name.
pub fn machine_id(reg: &dyn Registry, computer_name: &str) -> String {
    match reg.get(Hive::LocalMachine, r"SOFTWARE\Microsoft\Cryptography", "MachineGuid") {
        Some(RegValue::String(g)) if !g.is_empty() => g.to_ascii_lowercase(),
        _ => format!("name:{}", computer_name.to_ascii_lowercase()),
    }
}

pub fn computer_name() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "PC".into())
}

pub struct HistoryStore {
    path: PathBuf,
    file: File,
}

impl HistoryStore {
    pub fn open(path: PathBuf) -> Self {
        let file = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(File { version: 1, ..Default::default() });
        HistoryStore { path, file }
    }

    pub fn computers(&self) -> Vec<Computer> {
        let mut v: Vec<Computer> = self.file.computers.values().cloned().collect();
        v.sort_by_key(|c| std::cmp::Reverse(c.last_seen_ms));
        v
    }

    /// Adds (or updates, by batch id) a finished batch for this computer.
    pub fn record(&mut self, machine: &str, name: &str, os: &str, b: &Batch) -> Result<()> {
        let now = crate::queue::now_ms();
        let c = self.file.computers.entry(machine.to_string()).or_insert_with(|| Computer {
            id: machine.to_string(),
            name: name.to_string(),
            os: os.to_string(),
            first_seen_ms: now,
            last_seen_ms: now,
            entries: Vec::new(),
        });
        c.name = name.to_string();
        if !os.is_empty() {
            c.os = os.to_string();
        }
        c.last_seen_ms = now;
        let count = |f: fn(ItemStatus) -> bool| b.items.iter().filter(|i| f(i.status)).count();
        let e = Entry {
            batch_id: b.id,
            title: b.title.clone(),
            started_ms: b.started_ms,
            finished_ms: b.finished_ms,
            state: b.state,
            ok: count(ItemStatus::is_success),
            failed: count(|s| s == ItemStatus::Failed),
            cancelled: count(|s| s == ItemStatus::Cancelled),
            items: b.items.iter().map(|i| EntryItem { kind: i.kind.clone(), ref_id: i.ref_id.clone(), name: i.name.clone(), status: i.status, error: i.error }).collect(),
            log_path: b.log_path.clone(),
            report_path: b.report_path.clone(),
        };
        match c.entries.iter_mut().find(|x| x.batch_id == b.id && x.started_ms == b.started_ms) {
            Some(x) => *x = e,
            None => c.entries.insert(0, e),
        }
        c.entries.truncate(MAX_PER_PC);
        self.save()
    }

    pub fn forget(&mut self, machine: &str) -> Result<()> {
        self.file.computers.remove(machine);
        self.save()
    }

    fn save(&self) -> Result<()> {
        let json = serde_json::to_vec_pretty(&self.file).map_err(|e| Error::Other(e.to_string()))?;
        crate::fsutil::write_atomic(&self.path, &json)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{queue::new_batch, registry::MemRegistry};

    #[test]
    fn records_per_machine() {
        let d = tempfile::tempdir().unwrap();
        let mut reg = MemRegistry::default();
        assert_eq!(machine_id(&reg, "JOSE-PC"), "name:jose-pc");
        reg.set(Hive::LocalMachine, r"SOFTWARE\Microsoft\Cryptography", "MachineGuid", &RegValue::String("ABC-1".into())).unwrap();
        assert_eq!(machine_id(&reg, "JOSE-PC"), "abc-1");

        let mut h = HistoryStore::open(d.path().join("history.json"));
        let mut b = new_batch(1, &[]);
        b.state = BatchState::Finished;
        h.record("abc-1", "JOSE-PC", "Windows 11", &b).unwrap();
        h.record("abc-1", "JOSE-PC", "", &b).unwrap(); // same batch: updated, not duplicated
        h.record("def-2", "PORTATIL", "Windows 10", &new_batch(1, &[])).unwrap();
        let h2 = HistoryStore::open(d.path().join("history.json"));
        let cs = h2.computers();
        assert_eq!(cs.len(), 2);
        let jose = cs.iter().find(|c| c.id == "abc-1").unwrap();
        assert_eq!(jose.entries.len(), 1);
        assert_eq!(jose.os, "Windows 11");
    }
}
