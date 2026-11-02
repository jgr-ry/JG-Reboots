//! The PC's health beyond what it is made of: how worn and how hot each disk is (SMART,
//! NVMe health log, Windows' reliability counters), battery wear, TPM / Secure Boot /
//! BitLocker / activation, RAM slots and speeds, monitors and their refresh rate, network
//! adapters, uptime and the last Windows update.
//!
//! Two PowerShell scripts read it: one as the user (most of it) and one as administrator
//! (disk counters and SMART, TPM, BitLocker, battery wear on some laptops), run only when the
//! user asks for the full check. The disk verdict is decided here, from both, with the
//! thresholds CrystalDiskInfo uses (documented below).

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub const USER_SCRIPT: &str = include_str!("health/user.ps1");
pub const ADMIN_SCRIPT: &str = include_str!("health/admin.ps1");

/// A number that PowerShell may have printed as a number, a numeric string or nothing.
fn num<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .filter(|n: &f64| n.is_finite()))
}

fn text<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    })
}

fn nums<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<i64>, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(match v {
        Value::Array(a) => a.iter().filter_map(|x| x.as_i64()).collect(),
        Value::Number(n) => n.as_i64().into_iter().collect(),
        _ => vec![],
    })
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NvmeLog {
    #[serde(deserialize_with = "num")]
    pub critical_warning: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub temperature_c: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub available_spare_pct: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub available_spare_threshold_pct: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub percentage_used: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub tb_read: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub tb_written: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub power_cycles: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub power_on_hours: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub unsafe_shutdowns: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub media_errors: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub error_log_entries: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub warning_temp_minutes: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub critical_temp_minutes: Option<f64>,
}

/// Windows' storage reliability counters (`Get-StorageReliabilityCounter`, administrator).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Counters {
    #[serde(deserialize_with = "num")]
    pub wear_pct: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub temperature_c: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub power_on_hours: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub read_errors_uncorrected: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub write_errors_uncorrected: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub start_stop_cycle_count: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub load_unload_cycle_count: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub read_latency_max_ms: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub write_latency_max_ms: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub flush_latency_max_ms: Option<f64>,
}

/// SATA SMART attributes read through `MSStorageDriver_FailurePredictData` (administrator).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AtaSmart {
    #[serde(deserialize_with = "num")]
    pub reallocated_sectors: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub pending_sectors: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub offline_uncorrectable: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub reported_uncorrectable: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub power_on_hours_raw: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub power_cycles_raw: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub temperature_c: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub life_remaining_pct: Option<f64>,
    #[serde(deserialize_with = "text")]
    pub life_attr_id: String,
    /// Critical attributes whose value fell under the maker's threshold.
    pub below_threshold: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Good,
    Warning,
    Bad,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Verdict {
    pub level: Level,
    /// Why, as codes the UI explains (`life_low`, `reallocated_sectors`…), worst first.
    pub reasons: Vec<String>,
    /// Only Windows' own health flag was available (no SMART, NVMe log or counters).
    pub partial: bool,
    /// The temperature that counts as hot for this kind of disk, °C.
    pub temperature_limit_c: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiskHealth {
    #[serde(deserialize_with = "text")]
    pub device_id: String,
    #[serde(deserialize_with = "text")]
    pub model: String,
    /// All but the last four characters masked.
    #[serde(deserialize_with = "text")]
    pub serial: String,
    #[serde(deserialize_with = "text")]
    pub firmware: String,
    #[serde(deserialize_with = "num")]
    pub size_bytes: Option<f64>,
    /// 3 HDD, 4 SSD, 5 SCM, 0 unknown.
    #[serde(deserialize_with = "num")]
    pub media_type: Option<f64>,
    /// 17 NVMe, 11 SATA, 7 USB… (`MSFT_PhysicalDisk.BusType`).
    #[serde(deserialize_with = "num")]
    pub bus_type: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub spindle_speed: Option<f64>,
    /// 0 healthy, 1 warning, 2 unhealthy, 5 unknown.
    #[serde(deserialize_with = "num")]
    pub health_status: Option<f64>,
    #[serde(deserialize_with = "nums")]
    pub operational_status: Vec<i64>,
    #[serde(deserialize_with = "num")]
    pub life_remaining_pct: Option<f64>,
    #[serde(deserialize_with = "text")]
    pub life_source: String,
    #[serde(deserialize_with = "num")]
    pub temperature_c: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub power_on_hours: Option<f64>,
    #[serde(deserialize_with = "num")]
    pub tb_written: Option<f64>,
    pub nvme: Option<NvmeLog>,
    pub counters: Option<Counters>,
    pub ata: Option<AtaSmart>,
    pub ata_predict_failure: Option<bool>,
    /// Read with administrator rights (counters and SMART).
    pub detailed: bool,
    pub verdict: Verdict,
}

impl DiskHealth {
    pub fn nvme_bus(&self) -> bool {
        self.bus_type == Some(17.0)
    }
    /// A spinning disk: media type HDD, or a real spindle speed (u32::MAX means unknown).
    pub fn hdd(&self) -> bool {
        self.media_type == Some(3.0) || self.spindle_speed.is_some_and(|s| s > 0.0 && s < 4_294_967_295.0)
    }
}

/// Decides how a disk is doing. Thresholds:
/// - Bad: Windows says unhealthy; predictive failure or errors in its operational status;
///   SMART predicts failure or a critical attribute is under the maker's threshold; an NVMe
///   critical warning other than temperature; NVMe spare under its threshold; life used up.
/// - Warning: Windows warning / degraded / lost contact; on hard disks any reallocated,
///   pending or uncorrectable sector (CrystalDiskInfo's default caution is 1); life ≤ 10 %
///   (CrystalDiskInfo); NVMe spare at its threshold, temperature warning or media errors;
///   uncorrected read/write errors; latency over 10 s (Microsoft's note on the counters);
///   temperature at or over 50 °C (HDD), 60 °C (SATA SSD), 70 °C (NVMe). Temperature alone
///   never makes a disk "bad": it is a reading of this moment.
pub fn verdict(d: &DiskHealth) -> Verdict {
    let mut bad: Vec<&str> = Vec::new();
    let mut warn: Vec<&str> = Vec::new();
    let mut sources = 0;
    let (nvme, hdd) = (d.nvme_bus(), d.hdd());
    match d.health_status.map(|h| h as i64) {
        Some(2) => bad.push("health_unhealthy"),
        Some(1) => warn.push("health_warning"),
        _ => {}
    }
    let ops = &d.operational_status;
    if ops.contains(&5) {
        bad.push("predictive_failure");
    }
    if ops.contains(&6) || ops.contains(&7) {
        bad.push("operational_error");
    }
    if ops.contains(&3) {
        warn.push("degraded");
    }
    if ops.contains(&12) || ops.contains(&13) {
        warn.push("no_contact");
    }
    if d.ata_predict_failure == Some(true) {
        bad.push("smart_predict_failure");
    }
    if let Some(a) = &d.ata {
        sources += 1;
        if !a.below_threshold.is_empty() {
            bad.push("smart_attr_below_threshold");
        }
        if hdd && !nvme {
            if a.reallocated_sectors.unwrap_or(0.0) >= 1.0 {
                warn.push("reallocated_sectors");
            }
            if a.pending_sectors.unwrap_or(0.0) >= 1.0 {
                warn.push("pending_sectors");
            }
            if a.offline_uncorrectable.unwrap_or(0.0) >= 1.0 {
                warn.push("uncorrectable_sectors");
            }
        }
    }
    if let Some(n) = &d.nvme {
        sources += 1;
        let cw = n.critical_warning.unwrap_or(0.0) as i64;
        if cw & 0x3D != 0 {
            bad.push("nvme_critical_warning");
        } else if cw & 0x02 != 0 {
            warn.push("nvme_temperature_warning");
        }
        if let (Some(sp), Some(th)) = (n.available_spare_pct, n.available_spare_threshold_pct) {
            if th > 0.0 && th <= 100.0 {
                if sp < th {
                    bad.push("nvme_spare_below_threshold");
                } else if sp == th && th != 100.0 {
                    warn.push("nvme_spare_at_threshold");
                }
            }
        }
        if n.media_errors.unwrap_or(0.0) > 0.0 {
            warn.push("nvme_media_errors");
        }
    }
    if let Some(c) = &d.counters {
        sources += 1;
        if c.read_errors_uncorrected.unwrap_or(0.0) > 0.0 || c.write_errors_uncorrected.unwrap_or(0.0) > 0.0 {
            warn.push("uncorrected_errors");
        }
        // A hard disk waking from standby takes seconds to spin up: not a sign of trouble.
        if !hdd && [c.read_latency_max_ms, c.write_latency_max_ms, c.flush_latency_max_ms].iter().any(|x| x.unwrap_or(0.0) > 10_000.0) {
            warn.push("high_latency");
        }
    }
    if let Some(life) = d.life_remaining_pct {
        if life <= 0.0 {
            bad.push("life_exhausted");
        } else if life <= 10.0 {
            warn.push("life_low");
        }
    }
    let limit = if nvme {
        70
    } else if hdd {
        50
    } else {
        60
    };
    if d.temperature_c.is_some_and(|t| t >= limit as f64 && t < 125.0) {
        warn.push("temperature_high");
    }
    let level = if !bad.is_empty() {
        Level::Bad
    } else if !warn.is_empty() {
        Level::Warning
    } else if sources == 0 && !matches!(d.health_status.map(|h| h as i64), Some(0)) {
        Level::Unknown
    } else {
        Level::Good
    };
    let mut reasons: Vec<String> = bad.into_iter().chain(warn).map(String::from).collect();
    reasons.dedup();
    Verdict { level, reasons, partial: sources == 0, temperature_limit_c: limit }
}

/// Everything the health scripts read. `user` and `admin` are passed to the UI as they are
/// (each section may be null when its queries failed); disks are merged and judged here.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Health {
    pub disks: Vec<DiskHealth>,
    pub user: Value,
    pub admin: Option<Value>,
}

fn as_array(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(a)) => a.clone(),
        Some(o @ Value::Object(_)) => vec![o.clone()],
        _ => vec![],
    }
}

fn disks_of(v: &Value) -> Vec<DiskHealth> {
    as_array(v.get("disk").and_then(|d| d.get("physical"))).into_iter().filter_map(|x| serde_json::from_value(x).ok()).collect()
}

/// Builds the health report: the admin reading of a disk, when there is one, replaces the
/// user's (it has everything the user one has, plus counters and SMART).
pub fn build(user: Value, admin: Option<Value>) -> Health {
    let mut disks = disks_of(&user);
    if let Some(a) = &admin {
        for mut d in disks_of(a) {
            d.detailed = true;
            match disks.iter_mut().find(|x| x.device_id == d.device_id) {
                Some(x) => {
                    // The user script may have read the NVMe log when the admin one couldn't.
                    if d.nvme.is_none() {
                        d.nvme = x.nvme.take();
                    }
                    *x = d;
                }
                None => disks.push(d),
            }
        }
    }
    for d in &mut disks {
        if d.life_remaining_pct.is_none() {
            if let Some(used) = d.nvme.as_ref().and_then(|n| n.percentage_used) {
                d.life_remaining_pct = Some((100.0 - used).max(0.0));
                d.life_source = "nvme_log".into();
            }
        }
        if d.temperature_c.is_none() {
            d.temperature_c = d.nvme.as_ref().and_then(|n| n.temperature_c).filter(|t| *t > 0.0);
        }
        if d.power_on_hours.is_none() {
            d.power_on_hours = d.nvme.as_ref().and_then(|n| n.power_on_hours);
        }
        if d.tb_written.is_none() {
            d.tb_written = d.nvme.as_ref().and_then(|n| n.tb_written);
        }
        d.verdict = verdict(d);
    }
    disks.sort_by(|a, b| a.device_id.parse::<u32>().unwrap_or(u32::MAX).cmp(&b.device_id.parse::<u32>().unwrap_or(u32::MAX)));
    Health { disks, user, admin }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn disk(v: Value) -> DiskHealth {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn scripts_are_ascii_and_have_every_section() {
        for (s, sections) in [
            (USER_SCRIPT, &["system", "platform", "cpuRamGpu", "monitors", "network", "battery", "disk", "temperatures"][..]),
            (ADMIN_SCRIPT, &["disk", "battery", "platform"][..]),
        ] {
            assert!(s.is_ascii());
            for sec in sections {
                assert!(s.contains(&format!("Section '{sec}'")), "{sec}");
            }
            assert!(s.trim_end().ends_with("ConvertTo-Json -InputObject $out -Depth 7 -Compress"));
            // Serial numbers never leave the PC whole.
            assert!(!s.contains("serial = $p.SerialNumber") && !s.contains("serial = $m.SerialNumber"));
            let open = s.matches('{').count();
            assert_eq!(open, s.matches('}').count(), "braces");
        }
        assert!(!USER_SCRIPT.contains("Wlan"));
    }

    #[test]
    fn healthy_nvme_is_good() {
        let d = disk(
            json!({"deviceId":"0","busType":17,"mediaType":4,"healthStatus":0,"nvme":{"criticalWarning":0,"availableSparePct":100,"availableSpareThresholdPct":10,"percentageUsed":3,"mediaErrors":0,"temperatureC":41}}),
        );
        let h = build(json!({"disk":{"physical":[d]}}), None);
        let d = &h.disks[0];
        assert_eq!(d.life_remaining_pct, Some(97.0));
        assert_eq!(d.temperature_c, Some(41.0));
        assert_eq!(d.verdict.level, Level::Good);
        assert!(!d.verdict.partial);
        assert_eq!(d.verdict.temperature_limit_c, 70);
    }

    #[test]
    fn only_windows_flag_is_partial() {
        let d = disk(json!({"deviceId":"1","busType":11,"mediaType":4,"healthStatus":0,"operationalStatus":2}));
        let v = verdict(&d);
        assert_eq!(v.level, Level::Good);
        assert!(v.partial);
        let usb = disk(json!({"deviceId":"2","busType":7,"healthStatus":5}));
        assert_eq!(verdict(&usb).level, Level::Unknown);
    }

    #[test]
    fn worn_and_failing_disks() {
        let hdd = disk(
            json!({"deviceId":"0","mediaType":3,"spindleSpeed":7200,"healthStatus":0,"ata":{"reallocatedSectors":8,"pendingSectors":0,"belowThreshold":[]},"temperatureC":52}),
        );
        let v = verdict(&hdd);
        assert_eq!(v.level, Level::Warning);
        assert_eq!(v.reasons, ["reallocated_sectors", "temperature_high"]);
        // Reallocated sectors on an SSD are normal wear handling, not a warning.
        let ssd = disk(json!({"deviceId":"1","mediaType":4,"spindleSpeed":0,"healthStatus":0,"ata":{"reallocatedSectors":8,"belowThreshold":[]}}));
        assert_eq!(verdict(&ssd).level, Level::Good);
        let worn = disk(json!({"deviceId":"1","mediaType":4,"lifeRemainingPct":8,"ata":{"belowThreshold":[]}}));
        assert_eq!(verdict(&worn).reasons, ["life_low"]);
        let dead = disk(json!({"deviceId":"1","busType":17,"nvme":{"criticalWarning":4,"availableSparePct":5,"availableSpareThresholdPct":10}}));
        let v = verdict(&dead);
        assert_eq!(v.level, Level::Bad);
        assert_eq!(v.reasons, ["nvme_critical_warning", "nvme_spare_below_threshold"]);
        let hot = disk(json!({"deviceId":"1","busType":17,"nvme":{"criticalWarning":2}}));
        assert_eq!(verdict(&hot).level, Level::Warning);
        let failing = disk(json!({"deviceId":"1","healthStatus":2,"operationalStatus":[5,2]}));
        assert_eq!(verdict(&failing).reasons, ["health_unhealthy", "predictive_failure"]);
        // Unknown spindle speed (u32::MAX) doesn't make an SSD a hard disk.
        let unknown = disk(json!({"deviceId":"1","mediaType":0,"spindleSpeed":4294967295u64}));
        assert!(!unknown.hdd());
    }

    #[test]
    fn admin_reading_replaces_the_users() {
        let user = json!({"disk":{"physical":{"deviceId":"0","model":"Samsung SSD 990 PRO 2TB","busType":17,"healthStatus":0,"nvme":{"percentageUsed":2,"criticalWarning":0}}}});
        let admin = json!({"disk":{"physical":[{"deviceId":0,"model":"Samsung SSD 990 PRO 2TB","busType":"17","healthStatus":0,"counters":{"wearPct":2,"powerOnHours":1234,"readErrorsUncorrected":0}}]}});
        let h = build(user, Some(admin));
        assert_eq!(h.disks.len(), 1);
        let d = &h.disks[0];
        assert!(d.detailed);
        assert!(d.nvme.is_some(), "kept the user's NVMe log");
        assert_eq!(d.life_remaining_pct, Some(98.0));
        assert_eq!(d.verdict.level, Level::Good);
        assert!(build(json!({"disk":null}), None).disks.is_empty());
    }
}
