//! Installing one app: through winget, or by downloading a signed installer (apps published
//! with Tauri's updater, like Astra and Astra Zip).

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use base64::Engine;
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

/// The real installer: winget for winget packages, signed downloads for the rest.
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
            Source::TauriUpdater { manifest, pubkey, args, .. } => install_tauri(&self.download_dir, &app.id, manifest, pubkey, args, events, cancel),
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

// ── Signed downloads (Tauri updater) ─────────────────────────────────────

/// A minisign public key as Tauri stores it: base64 of the key file's text.
pub fn decode_pubkey(b64: &str) -> Result<minisign_verify::PublicKey, String> {
    let text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let line = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("untrusted comment:")).ok_or("empty key")?;
    minisign_verify::PublicKey::from_base64(line).map_err(|e| e.to_string())
}

/// Checks a Tauri updater signature (base64 of the `.sig` file) over `data`.
pub fn verify_signature(pubkey_b64: &str, signature_b64: &str, data: &[u8]) -> Result<(), String> {
    let pk = decode_pubkey(pubkey_b64)?;
    let sig_text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(signature_b64.trim()).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let sig = minisign_verify::Signature::decode(&sig_text).map_err(|e| e.to_string())?;
    pk.verify(data, &sig, false).map_err(|e| e.to_string())
}

#[derive(serde::Deserialize)]
struct UpdaterManifest {
    version: String,
    platforms: std::collections::HashMap<String, UpdaterPlatform>,
}

#[derive(serde::Deserialize)]
struct UpdaterPlatform {
    url: String,
    signature: String,
}

/// The installer to use from a Tauri `latest.json`.
pub struct Release {
    pub version: String,
    pub url: String,
    pub signature: String,
}

pub fn parse_updater_manifest(json: &str) -> Result<Release, String> {
    let m: UpdaterManifest = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let p = ["windows-x86_64-nsis", "windows-x86_64"].iter().find_map(|k| m.platforms.get(*k)).ok_or("no Windows x64 installer in the manifest")?;
    if !p.url.starts_with("https://") {
        return Err("the installer URL is not https".into());
    }
    Ok(Release { version: m.version, url: p.url.clone(), signature: p.signature.clone() })
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .user_agent(concat!("JG-Reboots/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Downloads a Tauri updater release and checks its signature. On error, the outcome to
/// report (network, integrity, cancelled…).
pub fn fetch_signed(manifest_url: &str, pubkey: &str, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> Result<(Vec<u8>, Release, String), Box<InstallOutcome>> {
    let mut log = String::new();
    let fail = |k: ErrorKind, command: &str, log: String| Box::new(InstallOutcome::failed(k, command.to_string(), log));
    events(InstallEvent::Phase(Phase::Preparing));
    events(InstallEvent::Progress(None));
    let agent = agent();

    let manifest = match agent.get(manifest_url).call().and_then(|mut r| r.body_mut().read_to_string()) {
        Ok(s) => s,
        Err(e) => return Err(fail(ErrorKind::Network, manifest_url, format!("Reading {manifest_url}: {e}\n"))),
    };
    let release = match parse_updater_manifest(&manifest) {
        Ok(r) => r,
        Err(e) => return Err(fail(ErrorKind::NotFound, manifest_url, format!("{manifest_url}: {e}\n"))),
    };
    log.push_str(&format!("Version {} from {}\n", release.version, release.url));

    events(InstallEvent::Phase(Phase::Downloading));
    let mut data = Vec::new();
    let download = (|| -> Result<(), String> {
        let mut resp = agent.get(&release.url).call().map_err(|e| e.to_string())?;
        let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
        let mut reader = resp.body_mut().with_config().limit(1 << 30).reader();
        let mut buf = [0u8; 64 * 1024];
        loop {
            if cancel.is_cancelled() {
                return Err("cancelled".into());
            }
            let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                return Ok(());
            }
            data.extend_from_slice(&buf[..n]);
            events(InstallEvent::Progress(total.map(|t| data.len() as f32 / t.max(1) as f32)));
        }
    })();
    match download {
        Ok(()) => log.push_str(&format!("Downloaded {} bytes\n", data.len())),
        Err(_) if cancel.is_cancelled() => {
            return Err(Box::new(InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command: release.url, output: log }))
        }
        Err(e) => return Err(fail(ErrorKind::Network, &release.url, format!("{log}Download failed: {e}\n"))),
    }

    // Never run what the publisher didn't sign.
    events(InstallEvent::Phase(Phase::Verifying));
    events(InstallEvent::Progress(None));
    if let Err(e) = verify_signature(pubkey, &release.signature, &data) {
        return Err(fail(ErrorKind::IntegrityCheck, &release.url, format!("{log}Signature check failed: {e}\n")));
    }
    log.push_str("Signature OK\n");
    Ok((data, release, log))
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

fn install_tauri(dir: &Path, app_id: &str, manifest_url: &str, pubkey: &str, args: &[String], events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome {
    let (data, release, log) = match fetch_signed(manifest_url, pubkey, events, cancel) {
        Ok(x) => x,
        Err(o) => return *o,
    };
    let path = dir.join(format!("{app_id}-{}-setup.exe", sanitize(&release.version)));
    let write = std::fs::create_dir_all(dir).and_then(|_| {
        let mut f = std::fs::File::create(&path)?;
        f.write_all(&data)?;
        f.sync_all()
    });
    if let Err(e) = write {
        return InstallOutcome::failed(ErrorKind::DiskFull, release.url, format!("{log}Saving {}: {e}\n", path.display()));
    }
    events(InstallEvent::Phase(Phase::Installing));
    let r = run_installer(&path.display().to_string(), args, cancel, log);
    let _ = std::fs::remove_file(&path);
    r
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

#[cfg(test)]
mod tests {
    use super::*;

    const ASTRA_ZIP_KEY: &str =
        "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDVGOTg4RUY2MTk3OURDNDUKUldSRjNIa1o5bzZZWDk0NTJiS2FEa1RlTmpiVzliRDVCNHJlTXkwdFZ4SmdMYk9vYUJ2M0JEa3MK";

    #[test]
    fn decodes_tauri_pubkeys() {
        assert!(decode_pubkey(ASTRA_ZIP_KEY).is_ok());
        assert!(decode_pubkey("bm90IGEga2V5").is_err());
        assert!(decode_pubkey("***").is_err());
    }

    #[test]
    fn manifest_prefers_nsis_and_requires_https() {
        let j = r#"{"version":"0.2.0","platforms":{
            "windows-x86_64":{"url":"https://a/x.exe","signature":"s1"},
            "windows-x86_64-nsis":{"url":"https://a/y.exe","signature":"s2"}}}"#;
        let r = parse_updater_manifest(j).unwrap();
        assert_eq!((r.version.as_str(), r.url.as_str(), r.signature.as_str()), ("0.2.0", "https://a/y.exe", "s2"));
        let insecure = r#"{"version":"1","platforms":{"windows-x86_64":{"url":"http://a/x.exe","signature":"s"}}}"#;
        assert!(parse_updater_manifest(insecure).is_err());
        assert!(parse_updater_manifest(r#"{"version":"1","platforms":{}}"#).is_err());
    }

    #[test]
    fn bad_signature_is_rejected() {
        let sig = base64::engine::general_purpose::STANDARD.encode("untrusted comment: x\nRUQ\ntrusted comment: y\nAAAA\n");
        assert!(verify_signature(ASTRA_ZIP_KEY, &sig, b"data").is_err());
    }

    /// End to end against the real Astra Zip release: downloads ~8 MB.
    /// `cargo test -p jgrcore -- --ignored real_astra_zip_signature`
    #[test]
    #[ignore]
    fn real_astra_zip_signature() {
        let agent = agent();
        let m = agent.get("https://raw.githubusercontent.com/jgr-ry/Astra-Zip-Updates/main/latest.json").call().unwrap().body_mut().read_to_string().unwrap();
        let r = parse_updater_manifest(&m).unwrap();
        let data = agent.get(&r.url).call().unwrap().body_mut().with_config().limit(1 << 30).read_to_vec().unwrap();
        verify_signature(ASTRA_ZIP_KEY, &r.signature, &data).unwrap();
        let mut tampered = data.clone();
        tampered[1000] ^= 1;
        assert!(verify_signature(ASTRA_ZIP_KEY, &r.signature, &tampered).is_err());
    }
}
