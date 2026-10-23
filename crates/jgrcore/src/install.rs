//! Installing one app: through winget, or by downloading a signed installer (apps published
//! with Tauri's updater, like Astra and Astra Zip).

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use base64::Engine;
use serde::Serialize;

use crate::{
    catalog::{App, Source},
    queue::CancelToken,
    winget::{self, ErrorKind, ExitClass},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
    fn failed(kind: ErrorKind, command: String, output: String) -> Self {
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
            Source::Winget { id, scope } => install_winget(&self.winget, id, scope.as_deref(), events, cancel),
            Source::TauriUpdater { manifest, pubkey, args, .. } => {
                install_tauri(&self.download_dir, &app.id, manifest, pubkey, args, events, cancel)
            }
            Source::Link { url } => InstallOutcome::failed(ErrorKind::NoApplicableInstaller, format!("open {url}"), String::new()),
        }
    }
}

// ── winget ───────────────────────────────────────────────────────────────

fn install_winget(
    winget: &Path,
    id: &str,
    scope: Option<&str>,
    events: &mut dyn FnMut(InstallEvent),
    cancel: &CancelToken,
) -> InstallOutcome {
    let args = winget::install_args(id, scope);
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

enum RunError {
    NotFound,
    Io(String),
}

/// Runs a command, passing its output (stdout and stderr) to `on_chunk` as it arrives.
/// Returns the exit code (`None` if it was cancelled and killed) and the whole output.
fn run_streaming(
    mut cmd: Command,
    cancel: &CancelToken,
    on_chunk: &mut dyn FnMut(&str),
) -> Result<(Option<i32>, String), RunError> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    hide_window(&mut cmd);
    let mut child: Child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            RunError::NotFound
        } else {
            RunError::Io(e.to_string())
        }
    })?;

    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let mut readers = Vec::new();
    for pipe in [child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>), child.stderr.take().map(|p| Box::new(p) as _)]
        .into_iter()
        .flatten()
    {
        let tx = tx.clone();
        readers.push(thread::spawn(move || {
            let mut pipe = pipe;
            let mut buf = [0u8; 4096];
            while let Ok(n) = pipe.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        }));
    }
    drop(tx);

    let mut all = Vec::new();
    let mut cancelled = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(bytes) => {
                on_chunk(&String::from_utf8_lossy(&bytes));
                all.extend_from_slice(&bytes);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            // Both pipes closed: the process is finishing.
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if cancel.is_cancelled() && !cancelled {
            cancelled = true;
            let _ = child.kill();
        }
    }
    for r in readers {
        let _ = r.join();
    }
    let status = child.wait().map_err(|e| RunError::Io(e.to_string()))?;
    let text = String::from_utf8_lossy(&all).into_owned();
    Ok((if cancelled { None } else { Some(status.code().unwrap_or(-1)) }, text))
}

#[cfg(windows)]
fn hide_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_window(_: &mut Command) {}

// ── Signed downloads (Tauri updater) ─────────────────────────────────────

/// A minisign public key as Tauri stores it: base64 of the key file's text.
pub fn decode_pubkey(b64: &str) -> Result<minisign_verify::PublicKey, String> {
    let text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let line = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("untrusted comment:")).ok_or("empty key")?;
    minisign_verify::PublicKey::from_base64(line).map_err(|e| e.to_string())
}

/// Checks a Tauri updater signature (base64 of the `.sig` file) over `data`.
pub fn verify_signature(pubkey_b64: &str, signature_b64: &str, data: &[u8]) -> Result<(), String> {
    let pk = decode_pubkey(pubkey_b64)?;
    let sig_text = String::from_utf8(
        base64::engine::general_purpose::STANDARD.decode(signature_b64.trim()).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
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
    let p = ["windows-x86_64-nsis", "windows-x86_64"]
        .iter()
        .find_map(|k| m.platforms.get(*k))
        .ok_or("no Windows x64 installer in the manifest")?;
    if !p.url.starts_with("https://") {
        return Err("the installer URL is not https".into());
    }
    Ok(Release { version: m.version, url: p.url.clone(), signature: p.signature.clone() })
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .user_agent(concat!("JG-Reboots/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

#[allow(clippy::too_many_arguments)]
fn install_tauri(
    dir: &Path,
    app_id: &str,
    manifest_url: &str,
    pubkey: &str,
    args: &[String],
    events: &mut dyn FnMut(InstallEvent),
    cancel: &CancelToken,
) -> InstallOutcome {
    let mut log = String::new();
    let fail = |k: ErrorKind, command: &str, log: String| InstallOutcome::failed(k, command.to_string(), log);
    events(InstallEvent::Phase(Phase::Preparing));
    events(InstallEvent::Progress(None));
    let agent = agent();

    let manifest = match agent.get(manifest_url).call().and_then(|mut r| r.body_mut().read_to_string()) {
        Ok(s) => s,
        Err(e) => return fail(ErrorKind::Network, manifest_url, format!("Reading {manifest_url}: {e}\n")),
    };
    let release = match parse_updater_manifest(&manifest) {
        Ok(r) => r,
        Err(e) => return fail(ErrorKind::NotFound, manifest_url, format!("{manifest_url}: {e}\n")),
    };
    log.push_str(&format!("Version {} from {}\n", release.version, release.url));

    // Download, with progress.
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
            return InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command: release.url, output: log }
        }
        Err(e) => return fail(ErrorKind::Network, &release.url, format!("{log}Download failed: {e}\n")),
    }

    // Never run what the publisher didn't sign.
    events(InstallEvent::Phase(Phase::Verifying));
    events(InstallEvent::Progress(None));
    if let Err(e) = verify_signature(pubkey, &release.signature, &data) {
        return fail(ErrorKind::IntegrityCheck, &release.url, format!("{log}Signature check failed: {e}\n"));
    }
    log.push_str("Signature OK\n");

    let path = dir.join(format!("{app_id}-{}-setup.exe", sanitize(&release.version)));
    let write = std::fs::create_dir_all(dir).and_then(|_| {
        let mut f = std::fs::File::create(&path)?;
        f.write_all(&data)?;
        f.sync_all()
    });
    if let Err(e) = write {
        return fail(ErrorKind::DiskFull, &release.url, format!("{log}Saving {}: {e}\n", path.display()));
    }

    events(InstallEvent::Phase(Phase::Installing));
    let command = format!("\"{}\" {}", path.display(), args.join(" "));
    let mut cmd = Command::new(&path);
    cmd.args(args);
    let run = run_streaming(cmd, cancel, &mut |_| {});
    let _ = std::fs::remove_file(&path);
    match run {
        Ok((None, out)) => InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command, output: log + &out },
        Ok((Some(0), out)) => InstallOutcome { outcome: Outcome::Installed, code: None, installer_code: Some(0), command, output: log + &out },
        Ok((Some(c), out)) => {
            // 1223 = ERROR_CANCELLED (the UAC prompt was declined)
            let outcome = if c == 1223 { Outcome::Cancelled } else { Outcome::Failed(ErrorKind::InstallerFailed) };
            InstallOutcome { outcome, code: None, installer_code: Some(c as i64), command, output: log + &out }
        }
        Err(RunError::NotFound) | Err(RunError::Io(_)) => fail(ErrorKind::InstallerFailed, &command, format!("{log}Could not start the installer\n")),
    }
}

fn sanitize(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASTRA_ZIP_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDVGOTg4RUY2MTk3OURDNDUKUldSRjNIa1o5bzZZWDk0NTJiS2FEa1RlTmpiVzliRDVCNHJlTXkwdFZ4SmdMYk9vYUJ2M0JEa3MK";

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
        let m = agent
            .get("https://raw.githubusercontent.com/jgr-ry/Astra-Zip-Updates/main/latest.json")
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        let r = parse_updater_manifest(&m).unwrap();
        let data = agent.get(&r.url).call().unwrap().body_mut().with_config().limit(1 << 30).read_to_vec().unwrap();
        verify_signature(ASTRA_ZIP_KEY, &r.signature, &data).unwrap();
        let mut tampered = data.clone();
        tampered[1000] ^= 1;
        assert!(verify_signature(ASTRA_ZIP_KEY, &r.signature, &tampered).is_err());
    }
}
