//! Talking to winget: the command lines we run and how we read its answers.
//!
//! winget's text output is translated into the Windows display language, so nothing here
//! depends on its words. We rely on three language-independent things:
//! - the **exit code** (an HRESULT from winget's own list, `AppInstallerErrors.h`);
//! - the **progress figures** it prints (`12.0 MB / 45.6 MB`, `40%`);
//! - the **JSON** of `winget export`, to know what is installed.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

/// Flags shared by every command so winget never stops to ask anything.
const NON_INTERACTIVE: [&str; 2] = ["--accept-source-agreements", "--disable-interactivity"];

/// The values winget accepts for `--installer-type`.
pub const INSTALLER_TYPES: &[&str] = &["exe", "msi", "msix", "inno", "nullsoft", "wix", "burn", "portable", "zip"];

/// `winget install` for one package, silent and exact.
pub fn install_args(id: &str, scope: Option<&str>) -> Vec<String> {
    install_args_with(id, scope, None)
}

/// [`install_args`] with a specific installer type.
pub fn install_args_with(id: &str, scope: Option<&str>, installer_type: Option<&str>) -> Vec<String> {
    let mut a: Vec<String> = ["install", "--id", id, "--exact", "--source", "winget", "--silent", "--accept-package-agreements"].into_iter().map(String::from).collect();
    if let Some(s) = scope {
        a.push("--scope".into());
        a.push(s.into());
    }
    if let Some(t) = installer_type {
        a.push("--installer-type".into());
        a.push(t.into());
    }
    a.extend(NON_INTERACTIVE.map(String::from));
    a
}

/// `winget export` of everything installed that comes from the winget source.
pub fn export_args(out_file: &str) -> Vec<String> {
    let mut a: Vec<String> = ["export", "--output", out_file, "--source", "winget"].into_iter().map(String::from).collect();
    a.extend(NON_INTERACTIVE.map(String::from));
    a
}

/// Package ids are `Publisher.Name[.More]`: letters, digits and `.-_+`, no spaces.
pub fn valid_package_id(id: &str) -> bool {
    id.contains('.') && !id.starts_with('.') && !id.ends_with('.') && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

// ── Exit codes ───────────────────────────────────────────────────────────

/// What went wrong, in terms the UI can explain. The UI translates each kind; the raw code
/// and winget's output go to the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    /// winget isn't on this PC (or is too old to run).
    WingetMissing,
    /// The package id isn't in the winget repository any more.
    NotFound,
    /// No installer for this PC's architecture, Windows version or the requested scope.
    NoApplicableInstaller,
    /// Download failed or the network is down.
    Network,
    /// The downloaded installer's hash or signature doesn't match: not run, on purpose.
    IntegrityCheck,
    DiskFull,
    /// The app (or a file of it) is open, or another install is running.
    InUse,
    /// Blocked by a group policy or by the installer itself (e.g. refuses admin rights).
    Blocked,
    /// The user cancelled the installer (or a UAC prompt).
    Cancelled,
    /// A dependency could not be installed.
    Dependency,
    /// Needs to restart Windows *before* it can install.
    RebootRequiredFirst,
    /// The installer itself failed (its own exit code is in the log).
    InstallerFailed,
    Unknown,
}

/// How a winget run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitClass {
    Installed,
    /// Installed, but Windows must restart to finish.
    InstalledRebootPending,
    /// Nothing to do: it was already there.
    AlreadyInstalled,
    Failed(ErrorKind),
}

/// Classifies winget's exit code (`AppInstallerErrors.h`, facility 0xA15).
pub fn classify_exit(code: i32) -> ExitClass {
    use ErrorKind::*;
    use ExitClass::*;
    match code as u32 {
        0 => Installed,
        // INSTALL_REBOOT_REQUIRED_TO_FINISH, INSTALL_REBOOT_INITIATED
        0x8A15_0109 | 0x8A15_010B => InstalledRebootPending,
        // PACKAGE_ALREADY_INSTALLED, INSTALL_ALREADY_INSTALLED, UPDATE_NOT_APPLICABLE,
        // UPGRADE_VERSION_NOT_NEWER, INSTALL_DOWNGRADE (a newer one is installed)
        0x8A15_0061 | 0x8A15_010D | 0x8A15_002B | 0x8A15_004F | 0x8A15_010E => AlreadyInstalled,
        // NO_APPLICATIONS_FOUND, NO_MANIFEST_FOUND, MISSING_PACKAGE
        0x8A15_0014 | 0x8A15_0017 | 0x8A15_004D => Failed(NotFound),
        // NO_APPLICABLE_INSTALLER, INSTALL_SYSTEM_NOT_SUPPORTED, SFS/DisplayCatalog "no applicable package"
        0x8A15_0010 | 0x8A15_0113 | 0x8A15_0080 | 0x8A15_0082 => Failed(NoApplicableInstaller),
        // DOWNLOAD_FAILED, INSTALL_NO_NETWORK, SOURCE_OPEN_FAILED, FAILED_TO_OPEN_ALL_SOURCES,
        // SERVICE_UNAVAILABLE, DOWNLOAD_SIZE_MISMATCH
        0x8A15_0008 | 0x8A15_0107 | 0x8A15_0045 | 0x8A15_004B | 0x8A15_006D | 0x8A15_002E => Failed(Network),
        // INSTALLER_HASH_MISMATCH, INSTALLER_SECURITY_CHECK_FAILED, PINNED_CERTIFICATE_MISMATCH,
        // SOURCE_DATA_INTEGRITY_FAILURE, INSTALLER_ZERO_BYTE_FILE
        0x8A15_0011 | 0x8A15_002D | 0x8A15_005E | 0x8A15_003F | 0x8A15_0086 => Failed(IntegrityCheck),
        0x8A15_0105 => Failed(DiskFull),
        // INSTALL_PACKAGE_IN_USE, INSTALL_IN_PROGRESS, FILE_IN_USE, IN_USE_BY_APPLICATION
        0x8A15_0101 | 0x8A15_0102 | 0x8A15_0103 | 0x8A15_0111 => Failed(InUse),
        // BLOCKED_BY_POLICY (x3), INSTALLER_PROHIBITS_ELEVATION, ADMIN_CONTEXT_ACTION_PROHIBITED,
        // COMMAND_REQUIRES_ADMIN
        0x8A15_003A | 0x8A15_010F | 0x8A15_001B | 0x8A15_001C | 0x8A15_0056 | 0x8A15_007D | 0x8A15_0019 => Failed(Blocked),
        // INSTALL_CANCELLED_BY_USER, CTRL_SIGNAL_RECEIVED, APPTERMINATION_RECEIVED; 0x800704C7 = ERROR_CANCELLED (UAC "No")
        0x8A15_010C | 0x8A15_0005 | 0x8A15_006A | 0x8007_04C7 => Failed(Cancelled),
        // INSTALL_MISSING_DEPENDENCY, INSTALL_DEPENDENCIES, DEPENDENCIES_VALIDATION_FAILED
        0x8A15_0104 | 0x8A15_0110 | 0x8A15_004C => Failed(Dependency),
        0x8A15_010A => Failed(RebootRequiredFirst),
        // SHELLEXEC_INSTALL_FAILED, MSI_INSTALL_FAILED, MSSTORE_INSTALL_FAILED,
        // PORTABLE_INSTALL_FAILED, INSTALL_CONTACT_SUPPORT, INSTALL_CUSTOM_ERROR,
        // INSTALL_INVALID_PARAMETER, INSTALL_INSUFFICIENT_MEMORY
        0x8A15_0006 | 0x8A15_0049 | 0x8A15_001E | 0x8A15_0052 | 0x8A15_0108 | 0x8A15_0115 | 0x8A15_0112 | 0x8A15_0106 => Failed(InstallerFailed),
        _ => Failed(Unknown),
    }
}

/// `0x8A150014` — how codes are written in winget's docs, so they can be searched.
pub fn hex(code: i32) -> String {
    format!("0x{:08X}", code as u32)
}

/// winget says "Installer failed with exit code: 1603" in every language, with the number
/// at the end of the line: that number is what the installer itself returned.
pub fn installer_exit_code(output: &str) -> Option<i64> {
    static RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)(?:exit code|código de salida|code de sortie|Exitcode|codice di uscita|código de saída)[^\d-]*(-?\d+)\s*$").unwrap());
    RE.captures_iter(output).last().and_then(|c| c[1].parse().ok())
}

// ── Progress ─────────────────────────────────────────────────────────────

/// What a chunk of winget output tells us about progress.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress {
    /// Bytes downloaded so far and total (download bar).
    Bytes { done: u64, total: u64 },
    /// A bare percentage (some steps only print this).
    Percent(f32),
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        match *self {
            Progress::Bytes { done, total } if total > 0 => (done as f32 / total as f32).clamp(0.0, 1.0),
            Progress::Bytes { .. } => 0.0,
            Progress::Percent(p) => (p / 100.0).clamp(0.0, 1.0),
        }
    }
}

/// Reads the last progress figure in a chunk of output (winget redraws its bar with `\r`,
/// so a chunk can hold several frames; the last one is current).
pub fn parse_progress(chunk: &str) -> Option<Progress> {
    static BYTES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d+(?:[.,]\d+)?)\s*(B|KB|MB|GB)\s*/\s*(\d+(?:[.,]\d+)?)\s*(B|KB|MB|GB)").unwrap());
    static PCT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[\s\]▒█])(\d{1,3})\s?%").unwrap());
    let b = BYTES.captures_iter(chunk).last().map(|c| (c.get(0).unwrap().end(), Progress::Bytes { done: to_bytes(&c[1], &c[2]), total: to_bytes(&c[3], &c[4]) }));
    let p = PCT.captures_iter(chunk).last().and_then(|c| {
        let v: f32 = c[1].parse().ok()?;
        (v <= 100.0).then(|| (c.get(0).unwrap().end(), Progress::Percent(v)))
    });
    match (b, p) {
        (Some(b), Some(p)) => Some(if b.0 >= p.0 { b.1 } else { p.1 }),
        (b, p) => b.or(p).map(|x| x.1),
    }
}

fn to_bytes(n: &str, unit: &str) -> u64 {
    let v: f64 = n.replace(',', ".").parse().unwrap_or(0.0);
    let m = match unit {
        "KB" => 1024.0,
        "MB" => 1024.0 * 1024.0,
        "GB" => 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    (v * m) as u64
}

/// Removes the progress-bar redraws from winget's output so the log stays readable:
/// keeps, for each line, only the last frame drawn over it with `\r`, and drops lines that
/// are only spinner or bar characters.
pub fn clean_output(raw: &str) -> String {
    let mut out = String::new();
    for line in raw.split('\n') {
        let last = line.rsplit('\r').find(|f| !f.trim().is_empty()).unwrap_or("");
        let t = last.trim_end();
        let only_noise = t.trim().chars().all(|c| matches!(c, '-' | '\\' | '|' | '/' | '█' | '▒' | ' '));
        if t.is_empty() || only_noise {
            continue;
        }
        out.push_str(t);
        out.push('\n');
    }
    out
}

// ── Installed packages ───────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Export {
    #[serde(default)]
    sources: Vec<ExportSource>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ExportSource {
    #[serde(default)]
    packages: Vec<ExportPackage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ExportPackage {
    package_identifier: String,
}

/// Package ids in a `winget export` file.
pub fn parse_export(json: &str) -> Result<Vec<String>, serde_json::Error> {
    let e: Export = serde_json::from_str(json.trim_start_matches('\u{feff}'))?;
    Ok(e.sources.into_iter().flat_map(|s| s.packages).map(|p| p.package_identifier).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_command_is_silent_exact_and_non_interactive() {
        let a = install_args("Google.Chrome", None);
        for f in ["--exact", "--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"] {
            assert!(a.iter().any(|x| x == f), "missing {f}");
        }
        assert_eq!(&a[..3], ["install", "--id", "Google.Chrome"]);
        assert!(!a.iter().any(|x| x == "--scope"));
        let b = install_args("Brave.Brave", Some("user"));
        let i = b.iter().position(|x| x == "--scope").unwrap();
        assert_eq!(b[i + 1], "user");
    }

    #[test]
    fn package_ids() {
        for ok in ["Google.Chrome", "Notepad++.Notepad++", "Zen-Team.Zen-Browser", "Python.Python.3.14"] {
            assert!(valid_package_id(ok), "{ok}");
        }
        for bad in ["Chrome", "Google Chrome", ".A", "A.", "a;b.c", "a.b&c"] {
            assert!(!valid_package_id(bad), "{bad}");
        }
    }

    #[test]
    fn exit_codes() {
        let c = |u: u32| classify_exit(u as i32);
        assert_eq!(classify_exit(0), ExitClass::Installed);
        assert_eq!(c(0x8A150061), ExitClass::AlreadyInstalled);
        assert_eq!(c(0x8A15002B), ExitClass::AlreadyInstalled);
        assert_eq!(c(0x8A150109), ExitClass::InstalledRebootPending);
        assert_eq!(c(0x8A150014), ExitClass::Failed(ErrorKind::NotFound));
        assert_eq!(c(0x8A150010), ExitClass::Failed(ErrorKind::NoApplicableInstaller));
        assert_eq!(c(0x8A150008), ExitClass::Failed(ErrorKind::Network));
        assert_eq!(c(0x8A150011), ExitClass::Failed(ErrorKind::IntegrityCheck));
        assert_eq!(c(0x8A150105), ExitClass::Failed(ErrorKind::DiskFull));
        assert_eq!(c(0x8A150101), ExitClass::Failed(ErrorKind::InUse));
        assert_eq!(c(0x8A150056), ExitClass::Failed(ErrorKind::Blocked));
        assert_eq!(c(0x800704C7), ExitClass::Failed(ErrorKind::Cancelled));
        assert_eq!(c(0x8A15010A), ExitClass::Failed(ErrorKind::RebootRequiredFirst));
        assert_eq!(c(0x8A150006), ExitClass::Failed(ErrorKind::InstallerFailed));
        assert_eq!(classify_exit(1), ExitClass::Failed(ErrorKind::Unknown));
        assert_eq!(hex(0x8A150014u32 as i32), "0x8A150014");
    }

    #[test]
    fn installer_exit_code_from_output() {
        assert_eq!(installer_exit_code("Starting package install...\nInstaller failed with exit code: 1603\n"), Some(1603));
        assert_eq!(installer_exit_code("El instalador produjo un error con el código de salida: 1618"), Some(1618));
        assert_eq!(installer_exit_code("Successfully installed"), None);
    }

    #[test]
    fn progress_bytes_and_percent() {
        let p = parse_progress("  ██████▒▒▒▒▒▒▒▒  12.0 MB / 48.0 MB").unwrap();
        assert!((p.fraction() - 0.25).abs() < 0.001);
        // several redraws in one chunk: the last one wins
        let p = parse_progress("\r  ██▒▒  1.0 MB / 10.0 MB\r  █████▒  5,0 MB / 10,0 MB").unwrap();
        assert!((p.fraction() - 0.5).abs() < 0.001);
        assert_eq!(parse_progress("  ████████▒▒  80%"), Some(Progress::Percent(80.0)));
        assert_eq!(parse_progress("Found Google Chrome [Google.Chrome] Version 156.0"), None);
        assert_eq!(parse_progress("150%"), None);
    }

    #[test]
    fn clean_output_drops_redraws() {
        let raw = "Found Chrome\n\r - \r \\ \r | \n  ██▒  1 MB / 2 MB\r  ███  2 MB / 2 MB\nSuccessfully installed\n";
        assert_eq!(clean_output(raw), "Found Chrome\n  ███  2 MB / 2 MB\nSuccessfully installed\n");
    }

    #[test]
    fn export_file() {
        let json = "\u{feff}{\"$schema\":\"x\",\"Sources\":[{\"Packages\":[{\"PackageIdentifier\":\"Git.Git\"},{\"PackageIdentifier\":\"VideoLAN.VLC\"}],\"SourceDetails\":{\"Name\":\"winget\"}}],\"WinGetVersion\":\"1.12\"}";
        assert_eq!(parse_export(json).unwrap(), ["Git.Git", "VideoLAN.VLC"]);
        assert!(parse_export("{\"Sources\":[]}").unwrap().is_empty());
    }
}
