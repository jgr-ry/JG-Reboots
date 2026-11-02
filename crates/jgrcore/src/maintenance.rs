//! One-shot upkeep for Windows: clean temporary files and caches, repair system files,
//! TRIM the SSDs, reset the network… Each action is a fixed PowerShell script from
//! `catalog/maintenance.json` (bundled in the app, never from a file the user picks), so
//! recipes and the UI only ever refer to actions by id.
//!
//! A script may end by printing `freed=<bytes>`: the UI turns it into "X freed". Actions
//! that can measure what they would free have a `measure` script that prints a number of
//! bytes (never changes anything).

use serde::{Deserialize, Serialize};

use crate::{catalog::Localized, Error, Result};

pub const BUNDLED: &str = include_str!("../../../catalog/maintenance.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceCatalog {
    pub format: String,
    pub version: u32,
    pub groups: Vec<MaintenanceGroup>,
    pub actions: Vec<MaintenanceAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceGroup {
    pub id: String,
    pub icon: String,
    pub name: Localized,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceAction {
    pub id: String,
    pub group: String,
    pub name: Localized,
    pub description: Localized,
    /// Runs as administrator (one UAC prompt per action).
    #[serde(default)]
    pub admin: bool,
    /// What it runs. Never shown in the UI, but logged.
    pub script: String,
    /// Prints how many bytes the action would free (read-only, same rights as `admin`
    /// only when `measureAdmin`; otherwise it runs as the user and may undercount).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<String>,
    /// Windows must restart for it to take effect (network reset).
    #[serde(default)]
    pub reboot: bool,
    /// Part of the one-click "quick maintenance".
    #[serde(default)]
    pub recommended: bool,
    /// Rough duration in minutes, to set expectations ("10–20 min").
    #[serde(default)]
    pub minutes: Option<String>,
    /// How long to wait before giving up, in seconds.
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    /// A caveat shown next to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Localized>,
    /// Can go in a recipe. Off for what deletes for good or cuts the network: a recipe runs on
    /// PCs nobody is looking at, and may come from someone else.
    #[serde(default = "yes")]
    pub recipe: bool,
}

fn yes() -> bool {
    true
}

fn default_timeout() -> u64 {
    1800
}

impl MaintenanceCatalog {
    pub fn bundled() -> Result<Self> {
        let c: MaintenanceCatalog = serde_json::from_str(BUNDLED).map_err(|e| Error::Catalog(format!("maintenance: {e}")))?;
        c.validate()?;
        Ok(c)
    }

    pub fn action(&self, id: &str) -> Option<&MaintenanceAction> {
        self.actions.iter().find(|a| a.id == id)
    }

    pub fn validate(&self) -> Result<()> {
        let mut errs = Vec::new();
        let groups: Vec<&str> = self.groups.iter().map(|g| g.id.as_str()).collect();
        let mut ids = std::collections::HashSet::new();
        for a in &self.actions {
            if !ids.insert(a.id.as_str()) {
                errs.push(format!("duplicate action {}", a.id));
            }
            if !groups.contains(&a.group.as_str()) {
                errs.push(format!("action {}: unknown group {}", a.id, a.group));
            }
            if a.script.trim().is_empty() {
                errs.push(format!("action {} runs nothing", a.id));
            }
            if a.timeout_secs == 0 || a.timeout_secs > 4 * 3600 {
                errs.push(format!("action {}: timeout out of range", a.id));
            }
            let mut texts = vec![&a.name, &a.description];
            if let Some(n) = &a.note {
                texts.push(n);
            }
            for l in texts {
                if l.get("es").is_none() || l.get("en").is_none() {
                    errs.push(format!("action {}: es/en text missing", a.id));
                }
            }
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(Error::Catalog(errs.join("; ")))
        }
    }
}

/// One PowerShell script that runs every `measure` (each in its own scope and try, so one
/// failing measure doesn't lose the rest) and prints `{ "<id>": bytes, … }`.
pub fn measure_all_script(c: &MaintenanceCatalog) -> String {
    let mut s = String::from("$r = [ordered]@{}\n");
    for a in &c.actions {
        if let Some(m) = &a.measure {
            s.push_str(&format!("try {{ $v = & {{ {m} }} | Select-Object -Last 1; if ($v -ne $null) {{ $r['{}'] = [double]$v }} }} catch {{}}\n", a.id));
        }
    }
    s.push_str("$r | ConvertTo-Json -Compress\n");
    s
}

/// Reads what [`measure_all_script`] printed.
pub fn parse_measures(v: &serde_json::Value) -> std::collections::BTreeMap<String, u64> {
    v.as_object()
        .map(|o| o.iter().filter_map(|(k, v)| v.as_f64().filter(|n| n.is_finite() && *n >= 0.0).map(|n| (k.clone(), n as u64))).collect())
        .unwrap_or_default()
}

/// The bytes an action reports as freed (`freed=<n>` on its last line that has one).
pub fn freed_bytes(output: &str) -> Option<u64> {
    output.lines().rev().find_map(|l| l.trim().strip_prefix("freed=")).and_then(|n| n.trim().parse().ok())
}

/// The action says Windows must restart to finish (`result=reboot`).
pub fn wants_reboot(output: &str) -> bool {
    output.lines().rev().find(|l| !l.trim().is_empty()).is_some_and(|l| l.trim() == "result=reboot")
}

/// The number a `measure` script printed (the last line that is a number).
pub fn parse_measure(output: &str) -> Option<u64> {
    output.lines().rev().find_map(|l| l.trim().parse::<f64>().ok()).filter(|n| n.is_finite() && *n >= 0.0).map(|n| n as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_catalog_is_valid() {
        let c = MaintenanceCatalog::bundled().unwrap();
        assert!(!c.actions.is_empty());
        for id in ["recycle-bin", "component-resetbase", "windows-old", "repair-network"] {
            assert!(!c.action(id).unwrap().recipe, "{id} must stay out of recipes");
        }
        for a in &c.actions {
            // Nothing in the bundled scripts may wipe a user folder or format anything.
            let s = a.script.to_ascii_lowercase();
            for bad in ["format-volume", "remove-item -recurse c:\\users", "rd /s /q c:\\", "clear-disk", "diskpart", "bcdedit /delete", "vssadmin delete"] {
                assert!(!s.contains(bad), "{}: {bad}", a.id);
            }
            // An SSD must never be defragmented: the drive action decides per media type.
            if s.contains("optimize-volume") {
                assert!(s.contains("mediatype"), "{} must check the media type", a.id);
            }
        }
    }

    #[test]
    fn measure_script_covers_every_measure() {
        let c = MaintenanceCatalog::bundled().unwrap();
        let s = measure_all_script(&c);
        for a in c.actions.iter().filter(|a| a.measure.is_some()) {
            assert!(s.contains(&format!("$r['{}']", a.id)));
        }
        let m = parse_measures(&serde_json::json!({"temp": 1024.0, "bad": -1, "x": "y"}));
        assert_eq!(m.len(), 1);
        assert_eq!(m["temp"], 1024);
    }

    #[test]
    fn reads_freed_and_measures() {
        assert_eq!(freed_bytes("removing…\nfreed=1048576\n"), Some(1_048_576));
        assert_eq!(freed_bytes("no number"), None);
        assert_eq!(parse_measure("WARNING: x\n12345\n"), Some(12345));
        assert_eq!(parse_measure("12345.0"), Some(12345));
        assert_eq!(parse_measure(""), None);
    }
}
