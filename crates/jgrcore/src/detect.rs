//! What is already on this PC: winget itself, and which catalog apps are installed.

use std::{path::Path, process::Command};

use serde::Serialize;

use crate::{
    catalog::{Catalog, Source},
    winget,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WingetInfo {
    pub available: bool,
    /// "1.12.350", without the leading "v".
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    pub winget: WingetInfo,
    /// Catalog app ids found installed.
    pub installed: Vec<String>,
}

fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

pub fn winget_info(winget: &Path) -> WingetInfo {
    match command(winget).arg("--version").output() {
        Ok(o) if o.status.success() => {
            let v = String::from_utf8_lossy(&o.stdout).trim().trim_start_matches('v').to_string();
            WingetInfo { available: true, version: (!v.is_empty()).then_some(v) }
        }
        _ => WingetInfo { available: false, version: None },
    }
}

/// Runs `winget export` into `scratch_dir` and maps what it lists to catalog apps; apps
/// outside winget are looked up in Windows' list of installed programs.
pub fn detect(catalog: &Catalog, winget: &Path, scratch_dir: &Path) -> Detection {
    let info = winget_info(winget);
    let mut installed = Vec::new();
    if info.available {
        let _ = std::fs::create_dir_all(scratch_dir);
        // A file of its own: two looks at once must not take each other's list away.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let out = scratch_dir.join(format!("winget-export-{}-{n}.json", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let ran = command(winget).args(winget::export_args(&out.to_string_lossy())).output();
        if ran.is_ok() {
            if let Ok(ids) = std::fs::read_to_string(&out).map_err(|_| ()).and_then(|s| winget::parse_export(&s).map_err(|_| ())) {
                installed.extend(map_winget_ids(catalog, &ids));
            }
        }
        let _ = std::fs::remove_file(&out);
    }
    let names = installed_display_names();
    for a in &catalog.apps {
        match &a.source {
            Source::GithubRelease { display_name, exact_name, .. } if names.iter().any(|n| is_named(n, display_name, *exact_name)) => installed.push(a.id.clone()),
            _ => {}
        }
    }
    Detection { winget: info, installed }
}

/// Whether an entry of "Apps & features" is the app `display_name`: the start of its name
/// (the version often follows) or, with `exact`, all of it ("Astra Zip" is not "ASTRA").
fn is_named(entry: &str, display_name: &str, exact: bool) -> bool {
    let (entry, name) = (entry.trim().to_lowercase(), display_name.trim().to_lowercase());
    if exact {
        entry == name
    } else {
        entry.starts_with(&name)
    }
}

/// Catalog apps whose winget id is in `ids` (winget ids are case-insensitive).
pub fn map_winget_ids(catalog: &Catalog, ids: &[String]) -> Vec<String> {
    catalog.apps.iter().filter(|a| matches!(&a.source, Source::Winget { id, .. } if ids.iter().any(|x| x.eq_ignore_ascii_case(id)))).map(|a| a.id.clone()).collect()
}

/// Names in "Apps & features" (both machine and per-user uninstall keys).
#[cfg(windows)]
pub fn installed_display_names() -> Vec<String> {
    use winreg::{enums::*, RegKey};
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    const KEY32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut out = Vec::new();
    for (root, path) in [(HKEY_CURRENT_USER, KEY), (HKEY_LOCAL_MACHINE, KEY), (HKEY_LOCAL_MACHINE, KEY32)] {
        let Ok(k) = RegKey::predef(root).open_subkey(path) else { continue };
        for sub in k.enum_keys().flatten() {
            if let Ok(name) = k.open_subkey(&sub).and_then(|s| s.get_value::<String, _>("DisplayName")) {
                out.push(name);
            }
        }
    }
    out
}

#[cfg(not(windows))]
pub fn installed_display_names() -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_ids_case_insensitively() {
        let c = Catalog::bundled().unwrap();
        let ids = vec!["google.chrome".to_string(), "VideoLAN.VLC".into(), "Some.Other".into()];
        let mut got = map_winget_ids(&c, &ids);
        got.sort();
        assert_eq!(got, ["chrome", "vlc"]);
    }

    #[test]
    fn astra_and_astra_zip_are_told_apart() {
        assert!(is_named("Yapfast version 0.5.1", "Yapfast", false));
        assert!(is_named("ASTRA", "astra", true));
        assert!(!is_named("Astra Zip", "ASTRA", true));
        let c = Catalog::bundled().unwrap();
        for id in ["astra", "astra-zip"] {
            assert!(matches!(c.app(id).unwrap().source, Source::GithubRelease { exact_name: true, .. }), "{id}");
        }
    }

    #[test]
    fn missing_winget_is_reported() {
        let i = winget_info(Path::new("/definitely/not/winget"));
        assert!(!i.available);
    }

    /// Two looks at the same time (the start and a profile being opened) shared one file: the
    /// first to finish deleted it and the other said that nothing was installed.
    #[cfg(windows)]
    #[test]
    fn two_looks_at_the_same_time_do_not_disturb_each_other() {
        let d = tempfile::tempdir().unwrap();
        let winget = d.path().join("winget.cmd");
        // export --output <file> …: writes the list, and takes a while to leave.
        std::fs::write(
            &winget,
            "@echo off\r\nif \"%~1\"==\"--version\" (echo v1.0& exit /b 0)\r\n\
             echo {\"Sources\":[{\"Packages\":[{\"PackageIdentifier\":\"VideoLAN.VLC\"}]}]}> \"%~3\"\r\n\
             ping -n 3 127.0.0.1 >nul\r\n",
        )
        .unwrap();
        let c = Catalog::bundled().unwrap();
        let look = || detect(&c, &winget, d.path()).installed.contains(&"vlc".to_string());
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(look);
            std::thread::sleep(std::time::Duration::from_millis(1000));
            let b = s.spawn(look);
            (a.join().unwrap(), b.join().unwrap())
        });
        assert!(a && b, "{a} {b}");
    }
}
