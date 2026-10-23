//! Runs the real winget installer path against a fake `winget` script, so the streaming,
//! progress and phase logic are tested without Windows. (Unix only: the fake is a shell script.)
#![cfg(unix)]

use std::{os::unix::fs::PermissionsExt, path::Path, time::Duration};

use jgrcore::{
    install::{InstallEvent, Installer, Outcome, Phase, SystemInstaller},
    queue::CancelToken,
    Catalog,
};

fn fake(dir: &Path, body: &str) -> SystemInstaller {
    let p = dir.join("winget");
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    SystemInstaller { winget: p, download_dir: dir.join("dl") }
}

#[test]
fn streams_progress_and_phases() {
    let d = tempfile::tempdir().unwrap();
    let inst = fake(
        d.path(),
        r#"echo "Found Google Chrome [Google.Chrome] Version 156.0"
printf '  ██▒▒▒▒▒▒  2.0 MB / 8.0 MB\r'; sleep 0.2
printf '  ████▒▒▒▒  4.0 MB / 8.0 MB\r'; sleep 0.2
printf '  ████████  8.0 MB / 8.0 MB\n'; sleep 0.2
echo "Successfully verified installer hash"
echo "Starting package install..."
echo "Successfully installed"
exit 0"#,
    );
    let c = Catalog::bundled().unwrap();
    let mut phases = Vec::new();
    let mut progress = Vec::new();
    let r = inst.install(
        c.app("chrome").unwrap(),
        &mut |e| match e {
            InstallEvent::Phase(p) => {
                if phases.last() != Some(&p) {
                    phases.push(p)
                }
            }
            InstallEvent::Progress(Some(f)) => progress.push(f),
            _ => {}
        },
        &CancelToken::new(),
    );
    assert_eq!(r.outcome, Outcome::Installed);
    assert_eq!(r.code, Some(0));
    assert_eq!(phases, [Phase::Preparing, Phase::Downloading, Phase::Installing]);
    assert!(progress.iter().any(|f| (*f - 0.25).abs() < 0.01), "{progress:?}");
    assert!(r.output.contains("Successfully installed"));
    assert!(r.command.starts_with("winget install --id Google.Chrome --exact"));
}

#[test]
fn reports_failure_with_the_installer_code() {
    let d = tempfile::tempdir().unwrap();
    let inst = fake(d.path(), "echo 'Installer failed with exit code: 1603'\nexit 1");
    let c = Catalog::bundled().unwrap();
    let r = inst.install(c.app("vlc").unwrap(), &mut |_| {}, &CancelToken::new());
    assert!(matches!(r.outcome, Outcome::Failed(_)));
    assert_eq!(r.installer_code, Some(1603));
}

#[test]
fn cancel_kills_the_process() {
    let d = tempfile::tempdir().unwrap();
    let inst = fake(d.path(), "echo start\nexec sleep 30");
    let c = Catalog::bundled().unwrap();
    let cancel = CancelToken::new();
    let c2 = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        c2.cancel();
    });
    let t = std::time::Instant::now();
    let r = inst.install(c.app("git").unwrap(), &mut |_| {}, &cancel);
    assert_eq!(r.outcome, Outcome::Cancelled);
    assert!(t.elapsed() < Duration::from_secs(5));
}

#[test]
fn missing_winget() {
    let d = tempfile::tempdir().unwrap();
    let inst = SystemInstaller { winget: d.path().join("nope"), download_dir: d.path().into() };
    let c = Catalog::bundled().unwrap();
    let r = inst.install(c.app("git").unwrap(), &mut |_| {}, &CancelToken::new());
    assert_eq!(r.outcome, Outcome::Failed(jgrcore::ErrorKind::WingetMissing));
}
