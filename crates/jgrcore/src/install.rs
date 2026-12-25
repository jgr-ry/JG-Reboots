//! Installing one app: through winget, or by downloading the installer its publisher
//! puts on GitHub (`github.rs`), like Astra and Astra Zip.

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use serde::Serialize;

use crate::{
    catalog::{App, Source},
    proc::{run_streaming, RunError},
    queue::CancelToken,
    winget::{self, ErrorKind, ExitClass},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Preparing,
    Downloading,
    Verifying,
    Installing,
}

#[derive(Debug, Clone)]
pub enum InstallEvent {
    Phase(Phase),
    /// 0..=1, or None when the step has no measurable progress.
    Progress(Option<f32>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Installed,
    InstalledRebootPending,
    AlreadyInstalled,
    Failed(ErrorKind),
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct InstallOutcome {
    pub outcome: Outcome,
    /// winget's exit code (an HRESULT), when winget ran.
    pub code: Option<i32>,
    /// The installer's own exit code, when known.
    pub installer_code: Option<i64>,
    /// What was run, for the log.
    pub command: String,
    /// Readable output for the log.
    pub output: String,
}

impl InstallOutcome {
    pub fn failed(kind: ErrorKind, command: String, output: String) -> Self {
        InstallOutcome { outcome: Outcome::Failed(kind), code: None, installer_code: None, command, output }
    }
}

/// Installs one app. Implementations must return (not panic) on every failure, and stop
/// promptly when `cancel` is set.
pub trait Installer: Send + Sync {
    fn install(&self, app: &App, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome;
}

/// The real installer: winget for winget packages, checked GitHub downloads for the rest.
pub struct SystemInstaller {
    /// Path or name of winget (tests point it at a fake).
    pub winget: PathBuf,
    /// Where downloads go while they are verified and run.
    pub download_dir: PathBuf,
}

impl SystemInstaller {
    pub fn new(download_dir: PathBuf) -> Self {
        SystemInstaller { winget: PathBuf::from("winget"), download_dir }
    }
}

impl Installer for SystemInstaller {
    fn install(&self, app: &App, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome {
        match &app.source {
            Source::Winget { id, scope, installer_type } => install_winget(&self.winget, id, scope.as_deref(), installer_type.as_deref(), events, cancel),
            Source::Link { url } => InstallOutcome::failed(ErrorKind::NoApplicableInstaller, format!("open {url}"), String::new()),
            Source::GithubRelease { repo, asset, args, .. } => install_github(&self.download_dir, &app.id, repo, asset, args, events, cancel),
        }
    }
}

// ── winget ───────────────────────────────────────────────────────────────

fn install_winget(winget: &Path, id: &str, scope: Option<&str>, installer_type: Option<&str>, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome {
    let args = winget::install_args_with(id, scope, installer_type);
    let command = format!("winget {}", args.join(" "));
    events(InstallEvent::Phase(Phase::Preparing));
    events(InstallEvent::Progress(None));

    let mut cmd = Command::new(winget);
    cmd.args(&args);
    let mut phase = Phase::Preparing;
    let run = run_streaming(cmd, cancel, &mut |chunk| {
        if let Some(p) = winget::parse_progress(chunk) {
            let next = match p {
                winget::Progress::Bytes { done, total } if total > 0 && done >= total => Phase::Installing,
                winget::Progress::Bytes { .. } => Phase::Downloading,
                winget::Progress::Percent(_) => phase,
            };
            if next != phase {
                phase = next;
                events(InstallEvent::Phase(phase));
            }
            events(InstallEvent::Progress(if phase == Phase::Installing { None } else { Some(p.fraction()) }));
        } else if phase == Phase::Downloading {
            // Text after the download bar: hash checked, installer starting.
            phase = Phase::Installing;
            events(InstallEvent::Phase(phase));
            events(InstallEvent::Progress(None));
        }
    });

    let (status, raw) = match run {
        Ok(r) => r,
        Err(RunError::NotFound) => return InstallOutcome::failed(ErrorKind::WingetMissing, command, String::new()),
        Err(RunError::Io(e)) => return InstallOutcome::failed(ErrorKind::Unknown, command, e),
    };
    let output = winget::clean_output(&raw);
    let Some(code) = status else {
        return InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command, output };
    };
    let outcome = match winget::classify_exit(code) {
        ExitClass::Installed => Outcome::Installed,
        ExitClass::InstalledRebootPending => Outcome::InstalledRebootPending,
        ExitClass::AlreadyInstalled => Outcome::AlreadyInstalled,
        ExitClass::Failed(ErrorKind::Cancelled) => Outcome::Cancelled,
        ExitClass::Failed(k) => Outcome::Failed(k),
    };
    let installer_code = winget::installer_exit_code(&output);
    InstallOutcome { outcome, code: Some(code), installer_code, command, output }
}

// ── Downloads ────────────────────────────────────────────────────────────

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .user_agent(concat!("JG-Reboots/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Runs an installer that is already on disk and maps its exit code like winget does.
pub fn run_installer(program: &str, args: &[String], cancel: &CancelToken, log: String) -> InstallOutcome {
    let command = format!("\"{program}\" {}", args.join(" "));
    let mut cmd = Command::new(program);
    cmd.args(args);
    match run_streaming(cmd, cancel, &mut |_| {}) {
        Ok((None, out)) => InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command, output: log + &out },
        Ok((Some(c), out)) => {
            let outcome = match c {
                0 => Outcome::Installed,
                // ERROR_SUCCESS_REBOOT_REQUIRED, ERROR_SUCCESS_REBOOT_INITIATED
                3010 | 1641 => Outcome::InstalledRebootPending,
                // ERROR_CANCELLED (UAC declined), ERROR_INSTALL_USEREXIT
                1223 | 1602 => Outcome::Cancelled,
                // ERROR_INSTALL_ALREADY_RUNNING
                1618 => Outcome::Failed(ErrorKind::InUse),
                // ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL
                112 | 39 => Outcome::Failed(ErrorKind::DiskFull),
                _ => Outcome::Failed(ErrorKind::InstallerFailed),
            };
            InstallOutcome { outcome, code: None, installer_code: Some(c as i64), command, output: log + &out }
        }
        Err(_) => InstallOutcome::failed(ErrorKind::InstallerFailed, command, format!("{log}Could not start the installer\n")),
    }
}

fn install_github(dir: &Path, app_id: &str, repo: &str, pattern: &str, args: &[String], events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome {
    let (data, asset, _tag, log) = match crate::github::fetch(repo, pattern, events, cancel) {
        Ok(x) => x,
        Err(o) => return *o,
    };
    let path = dir.join(format!("{app_id}-{}", sanitize(&asset.name)));
    let write = std::fs::create_dir_all(dir).and_then(|_| {
        let mut f = std::fs::File::create(&path)?;
        f.write_all(&data)?;
        f.sync_all()
    });
    if let Err(e) = write {
        return InstallOutcome::failed(ErrorKind::DiskFull, asset.browser_download_url, format!("{log}Saving {}: {e}\n", path.display()));
    }
    events(InstallEvent::Phase(Phase::Installing));
    let (program, a) = crate::github::command_for(&path.display().to_string(), &asset.name, args);
    let r = run_installer(&program, &a, cancel, log);
    let _ = std::fs::remove_file(&path);
    r
}

pub fn sanitize(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect()
}
