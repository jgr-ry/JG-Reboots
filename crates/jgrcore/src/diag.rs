//! Diagnostics: is everything JG Reboots relies on in place, and a zip with what's needed
//! to report a problem.

use std::{io::Write, path::Path, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{detect, proc, Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Ok,
    Warn,
    Fail,
    Info,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// "winget", "wingetDownload", "sources", "network", "disk", "pendingReboot", "admin",
    /// "webview2", "windows".
    pub id: String,
    pub level: Level,
    /// The measured value ("1.12.350", "42.0 GB", "yes"…), shown as is.
    pub value: String,
}

pub const SCRIPT: &str = r#"
$k = @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending','HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired')
$pending = ($k | Where-Object { Test-Path $_ }).Count -gt 0
try { if ((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -Name PendingFileRenameOperations -ErrorAction Stop).PendingFileRenameOperations) { $pending = $true } } catch {}
$d = Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='$env:SystemDrive'"
$wv = ''
foreach ($p in 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}','HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}') { try { $v = (Get-ItemProperty $p -ErrorAction Stop).pv; if ($v) { $wv = $v; break } } catch {} }
$os = Get-CimInstance Win32_OperatingSystem
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
[ordered]@{ pendingReboot = $pending; freeBytes = [uint64]$d.FreeSpace; sizeBytes = [uint64]$d.Size; webview2 = "$wv"; os = "$($os.Caption) $($os.Version)"; build = [int]$os.BuildNumber; admin = $admin } | ConvertTo-Json -Compress
"#;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SystemFacts {
    pub pending_reboot: bool,
    pub free_bytes: u64,
    pub size_bytes: u64,
    pub webview2: String,
    pub os: String,
    pub build: u32,
    pub admin: bool,
}

/// winget's version as numbers ("1.12.350" → [1, 12, 350]).
pub fn version_parts(v: &str) -> Vec<u32> {
    v.trim_start_matches('v').split(['.', '-']).map_while(|p| p.parse().ok()).collect()
}

pub fn at_least(v: &str, min: &[u32]) -> bool {
    let p = version_parts(v);
    for (i, m) in min.iter().enumerate() {
        let x = p.get(i).copied().unwrap_or(0);
        if x != *m {
            return x > *m;
        }
    }
    true
}

/// Turns the measurements into checks (pure, so it's tested).
pub fn evaluate(winget: &detect::WingetInfo, sources_ok: Option<bool>, network_ok: bool, f: &SystemFacts) -> Vec<Check> {
    let c = |id: &str, level, value: String| Check { id: id.into(), level, value };
    let mut out = Vec::new();
    match &winget.version {
        Some(v) if winget.available => {
            out.push(c("winget", Level::Ok, v.clone()));
            out.push(c("wingetDownload", if at_least(v, &[1, 6]) { Level::Ok } else { Level::Warn }, v.clone()));
        }
        _ => out.push(c("winget", Level::Fail, String::new())),
    }
    if let Some(s) = sources_ok {
        out.push(c("sources", if s { Level::Ok } else { Level::Fail }, String::new()));
    }
    out.push(c("network", if network_ok { Level::Ok } else { Level::Fail }, String::new()));
    let free_gb = f.free_bytes as f64 / 1e9;
    out.push(c(
        "disk",
        if free_gb < 5.0 {
            Level::Fail
        } else if free_gb < 20.0 {
            Level::Warn
        } else {
            Level::Ok
        },
        format!("{free_gb:.1} GB"),
    ));
    out.push(c("pendingReboot", if f.pending_reboot { Level::Warn } else { Level::Ok }, String::new()));
    // JG Reboots should run as the user: some installers refuse admin rights.
    out.push(c("admin", if f.admin { Level::Warn } else { Level::Ok }, String::new()));
    out.push(c("webview2", if f.webview2.is_empty() { Level::Info } else { Level::Ok }, f.webview2.clone()));
    out.push(c("windows", if f.build >= 17763 || f.build == 0 { Level::Info } else { Level::Fail }, f.os.clone()));
    out
}

/// Runs every check (a few seconds).
pub fn run(winget_path: &Path) -> Vec<Check> {
    let w = detect::winget_info(winget_path);
    let sources = w.available.then(|| {
        let mut c = std::process::Command::new(winget_path);
        c.args(["source", "list", "--disable-interactivity"]);
        proc::hide_window(&mut c);
        c.output().map(|o| o.status.success()).unwrap_or(false)
    });
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).build().into();
    let network = agent.head("https://cdn.winget.microsoft.com/cache/source.msix").call().is_ok();
    let facts = if cfg!(windows) {
        proc::powershell_json(SCRIPT, Duration::from_secs(40)).ok().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
    } else {
        SystemFacts::default()
    };
    evaluate(&w, sources, network, &facts)
}

/// Writes a zip with the given files (diagnostics, inventory, logs) to `dest`.
pub fn bundle(dest: &Path, files: &[(String, Vec<u8>)]) -> Result<()> {
    let io = |e: std::io::Error| Error::Io(e.to_string());
    let f = std::fs::File::create(dest).map_err(io)?;
    let mut z = zip::ZipWriter::new(f);
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in files {
        z.start_file(name, o).map_err(|e| Error::Io(e.to_string()))?;
        z.write_all(bytes).map_err(io)?;
    }
    z.finish().map_err(|e| Error::Io(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(at_least("1.12.350", &[1, 6]));
        assert!(at_least("v1.6.0", &[1, 6]));
        assert!(!at_least("1.5.999", &[1, 6]));
        assert!(at_least("2.0", &[1, 6]));
    }

    #[test]
    fn evaluation() {
        let f = SystemFacts { free_bytes: 10_000_000_000, pending_reboot: true, admin: true, build: 26100, os: "Windows 11".into(), ..Default::default() };
        let w = detect::WingetInfo { available: true, version: Some("1.5.1".into()) };
        let c = evaluate(&w, Some(true), false, &f);
        let get = |id: &str| c.iter().find(|x| x.id == id).unwrap().level;
        assert_eq!(get("wingetDownload"), Level::Warn);
        assert_eq!(get("network"), Level::Fail);
        assert_eq!(get("disk"), Level::Warn);
        assert_eq!(get("pendingReboot"), Level::Warn);
        assert_eq!(get("admin"), Level::Warn);
        let none = evaluate(&detect::WingetInfo { available: false, version: None }, None, true, &SystemFacts::default());
        assert_eq!(none[0].level, Level::Fail);
        assert!(!none.iter().any(|x| x.id == "sources"));
    }

    #[test]
    fn bundle_zips() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("diag.zip");
        bundle(&p, &[("a.json".into(), b"{}".to_vec())]).unwrap();
        let z = zip::ZipArchive::new(std::fs::File::open(p).unwrap()).unwrap();
        assert_eq!(z.len(), 1);
    }
}
