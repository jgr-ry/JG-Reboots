//! Themes: the macOS look made for JoseGR — own sounds and icons, plus macOS cursors built
//! from apple_cursor (GPL-3.0, license inside the pack). The pack ships inside the program
//! (a zip, ~4 MB) and is unpacked to `%LOCALAPPDATA%\JG Reboots\themes\macos`, a folder that
//! doesn't move even in portable mode, because Windows keeps pointing at those files.
//!
//! Each part (sounds, cursors, icons, folder icons) is applied by a PowerShell script that
//! first saves every registry value it is about to change (`backup-<part>.json`, only once),
//! so turning it off puts back exactly what was there. Everything is the user's own (HKCU)
//! except folder icons, which Windows only reads from HKLM (administrator).

use std::{
    io::Read,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{programs::ps_quote, Error, Result};

/// Where the cursors come from (GPL-3.0): the credits link in the app.
pub const CURSORS_SOURCE: &str = "https://github.com/ful1e5/apple_cursor";

pub const MACOS_PACK: &[u8] = include_bytes!("../../../assets/themes/macos.zip");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Sounds,
    Cursors,
    Icons,
    FolderIcons,
}

impl Part {
    pub const ALL: [Part; 4] = [Part::Sounds, Part::Cursors, Part::Icons, Part::FolderIcons];

    pub fn admin(self) -> bool {
        matches!(self, Part::FolderIcons)
    }

    pub fn key(self) -> &'static str {
        match self {
            Part::Sounds => "sounds",
            Part::Cursors => "cursors",
            Part::Icons => "icons",
            Part::FolderIcons => "folder-icons",
        }
    }
}

/// Which sound plays for which Windows event: (app, event, file in Sonidos/).
pub const SOUNDS: &[(&str, &str, &str)] = &[
    (".Default", ".Default", "Pop.wav"),
    (".Default", "SystemAsterisk", "Tink.wav"),
    (".Default", "SystemExclamation", "Funk.wav"),
    (".Default", "SystemHand", "Basso.wav"),
    (".Default", "SystemNotification", "Glass.wav"),
    (".Default", "SystemQuestion", "Purr.wav"),
    (".Default", "Notification.Default", "Glass.wav"),
    (".Default", "Notification.Reminder", "Glass.wav"),
    (".Default", "Notification.Mail", "Correo nuevo.wav"),
    (".Default", "Notification.IM", "Mensaje.wav"),
    (".Default", "MailBeep", "Correo nuevo.wav"),
    (".Default", "DeviceConnect", "Hero.wav"),
    (".Default", "DeviceDisconnect", "Bottle.wav"),
    (".Default", "DeviceFail", "Basso.wav"),
    (".Default", "WindowsUAC", "Purr.wav"),
    ("Explorer", "EmptyRecycleBin", "Papelera.wav"),
];

/// Windows' cursor roles and the file for each, in the order a cursor scheme lists them.
pub const CURSORS: &[(&str, &str)] = &[
    ("Arrow", "Pointer.cur"),
    ("Help", "Help.cur"),
    ("AppStarting", "Work.ani"),
    ("Wait", "Busy.ani"),
    ("Crosshair", "Cross.cur"),
    ("IBeam", "Text.cur"),
    ("NWPen", "Handwriting.cur"),
    ("No", "Unavailiable.cur"),
    ("SizeNS", "Vert.cur"),
    ("SizeWE", "Horz.cur"),
    ("SizeNWSE", "Dng1.cur"),
    ("SizeNESW", "Dng2.cur"),
    ("SizeAll", "Move.cur"),
    ("UpArrow", "Alternate.cur"),
    ("Hand", "Link.cur"),
    ("Pin", "Pin.cur"),
    ("Person", "Person.cur"),
];

const SCHEME: &str = "macOS (JG Reboots)";
const SOUND_SCHEME: &str = "jgr-macos";
const RECYCLE_ICON: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon";
const PC_ICON: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\DefaultIcon";
const SHELL_ICONS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons";

/// Where the macOS pack lives: `%LOCALAPPDATA%\JG Reboots\themes\macos`.
pub fn macos_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("JG Reboots").join("themes").join("macos"))
}

/// The sound files, for the list and the preview buttons.
pub fn sound_files() -> Vec<&'static str> {
    let mut v: Vec<&str> = SOUNDS.iter().map(|s| s.2).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Unpacks the macOS pack into `dest` (overwriting, so a newer pack replaces an older one).
/// Only names inside the pack's own folders are written.
pub fn extract(dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(MACOS_PACK)).map_err(|e| Error::Other(format!("theme pack: {e}")))?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| Error::Other(format!("theme pack: {e}")))?;
        let Some(rel) = f.enclosed_name() else { continue };
        let out = dest.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut bytes = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut bytes)?;
        // Skip identical files: Windows may hold a cursor file open while it is in use.
        if std::fs::read(&out).ok().as_deref() == Some(bytes.as_slice()) {
            continue;
        }
        std::fs::write(&out, bytes)?;
    }
    Ok(())
}

/// Shared PowerShell helpers: read, write and delete registry values through .NET (works for
/// the default value too), save what is there once, and put it back.
const HELPERS: &str = r#"
function JgRoot($h) { if ($h -eq 'HKLM') { [Microsoft.Win32.Registry]::LocalMachine } else { [Microsoft.Win32.Registry]::CurrentUser } }
function JgGet($e) {
  $k = (JgRoot $e.h).OpenSubKey($e.s); if (-not $k) { return $null }
  try { $v = $k.GetValue($e.n, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); if ($null -eq $v) { return $null }; return @{ v = "$v"; t = [string]$k.GetValueKind($e.n) } } finally { $k.Close() }
}
function JgSet($e, $v, $t) {
  $k = (JgRoot $e.h).CreateSubKey($e.s)
  try { if ($t -eq 'DWord') { $v = [int]$v }; $k.SetValue($e.n, $v, [Microsoft.Win32.RegistryValueKind]$t) } finally { $k.Close() }
}
function JgDel($e) { $k = (JgRoot $e.h).OpenSubKey($e.s, $true); if ($k) { try { $k.DeleteValue($e.n, $false) } finally { $k.Close() } } }
function JgSave($file, $entries) {
  if (Test-Path -LiteralPath $file) { return }
  $out = foreach ($e in $entries) { $c = JgGet $e; [ordered]@{ h = $e.h; s = $e.s; n = $e.n; v = $(if ($c) { $c.v } else { $null }); t = $(if ($c) { $c.t } else { $null }) } }
  ConvertTo-Json -InputObject @($out) -Depth 3 | Set-Content -LiteralPath $file -Encoding UTF8
}
function JgRestore($file) {
  if (-not (Test-Path -LiteralPath $file)) { return }
  foreach ($i in @(Get-Content -LiteralPath $file -Raw | ConvertFrom-Json)) { if ($null -eq $i.v) { JgDel $i } else { JgSet $i $i.v $i.t } }
  Remove-Item -LiteralPath $file -Force
}
"#;

const SPI_CURSORS: &str = r#"
try { Add-Type -Namespace JgTheme -Name Spi -MemberDefinition '[DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint a, uint u, System.IntPtr p, uint f);' -ErrorAction Stop } catch {}
try { [void][JgTheme.Spi]::SystemParametersInfo(0x57, 0, [System.IntPtr]::Zero, 3) } catch {}
"#;

fn entry(h: &str, s: &str, n: &str) -> String {
    format!("@{{ h = '{h}'; s = {}; n = {} }}", ps_quote(s), ps_quote(n))
}

/// PowerShell that turns one part on or off. `dir` is where the pack was unpacked.
pub fn script(part: Part, dir: &Path, enable: bool) -> String {
    let base = dir.display().to_string();
    let backup = ps_quote(&format!("{base}\\backup-{}.json", part.key()));
    let file = |folder: &str, f: &str| ps_quote(&format!("{base}\\{folder}\\{f}"));
    let mut s = String::from(HELPERS);
    match (part, enable) {
        (Part::Sounds, true) => {
            let mut entries: Vec<String> = SOUNDS.iter().map(|(a, e, _)| entry("HKCU", &format!(r"AppEvents\Schemes\Apps\{a}\{e}\.Current"), "")).collect();
            entries.push(entry("HKCU", r"AppEvents\Schemes", ""));
            s.push_str(&format!("JgSave {backup} @({})\n", entries.join(", ")));
            for (a, e, f) in SOUNDS {
                let p = file("Sonidos", f);
                s.push_str(&format!("JgSet {} {p} 'String'\n", entry("HKCU", &format!(r"AppEvents\Schemes\Apps\{a}\{e}\.Current"), "")));
                s.push_str(&format!("JgSet {} {p} 'String'\n", entry("HKCU", &format!(r"AppEvents\Schemes\Apps\{a}\{e}\{SOUND_SCHEME}"), "")));
            }
            s.push_str(&format!("JgSet {} {} 'String'\n", entry("HKCU", &format!(r"AppEvents\Schemes\Names\{SOUND_SCHEME}"), ""), ps_quote("macOS")));
            s.push_str(&format!("JgSet {} '{SOUND_SCHEME}' 'String'\n", entry("HKCU", r"AppEvents\Schemes", "")));
        }
        (Part::Sounds, false) => {
            s.push_str(&format!("JgRestore {backup}\n"));
            s.push_str(&format!("Remove-Item -LiteralPath 'HKCU:\\AppEvents\\Schemes\\Names\\{SOUND_SCHEME}' -Recurse -Force -ErrorAction SilentlyContinue\n"));
            for (a, e, _) in SOUNDS {
                s.push_str(&format!(
                    "Remove-Item -LiteralPath {} -Recurse -Force -ErrorAction SilentlyContinue\n",
                    ps_quote(&format!(r"HKCU:\AppEvents\Schemes\Apps\{a}\{e}\{SOUND_SCHEME}"))
                ));
            }
        }
        (Part::Cursors, true) => {
            let mut entries: Vec<String> = CURSORS.iter().map(|(n, _)| entry("HKCU", r"Control Panel\Cursors", n)).collect();
            entries.push(entry("HKCU", r"Control Panel\Cursors", ""));
            entries.push(entry("HKCU", r"Control Panel\Cursors", "Scheme Source"));
            s.push_str(&format!("JgSave {backup} @({})\n", entries.join(", ")));
            let list: Vec<String> = CURSORS.iter().map(|(_, f)| format!("{base}\\Cursores\\{f}")).collect();
            for (n, f) in CURSORS {
                s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", r"Control Panel\Cursors", n), file("Cursores", f)));
            }
            s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", r"Control Panel\Cursors\Schemes", SCHEME), ps_quote(&list.join(","))));
            s.push_str(&format!("JgSet {} {} 'String'\n", entry("HKCU", r"Control Panel\Cursors", ""), ps_quote(SCHEME)));
            s.push_str(&format!("JgSet {} 1 'DWord'\n", entry("HKCU", r"Control Panel\Cursors", "Scheme Source")));
            s.push_str(SPI_CURSORS);
        }
        (Part::Cursors, false) => {
            s.push_str(&format!("JgRestore {backup}\n"));
            s.push_str(&format!("JgDel {}\n", entry("HKCU", r"Control Panel\Cursors\Schemes", SCHEME)));
            s.push_str(SPI_CURSORS);
        }
        (Part::Icons, true) => {
            let entries = [entry("HKCU", RECYCLE_ICON, ""), entry("HKCU", RECYCLE_ICON, "Full"), entry("HKCU", RECYCLE_ICON, "Empty"), entry("HKCU", PC_ICON, "")];
            s.push_str(&format!("JgSave {backup} @({})\n", entries.join(", ")));
            let ico = |f: &str| ps_quote(&format!("{base}\\Iconos\\{f},0"));
            s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", RECYCLE_ICON, ""), ico("bin_empty.ico")));
            s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", RECYCLE_ICON, "Empty"), ico("bin_empty.ico")));
            s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", RECYCLE_ICON, "Full"), ico("bin_full.ico")));
            s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", PC_ICON, ""), ico("pc.ico")));
            s.push_str("try { & \"$env:SystemRoot\\System32\\ie4uinit.exe\" -show } catch {}\n");
        }
        (Part::Icons, false) => {
            s.push_str(&format!("JgRestore {backup}\n"));
            s.push_str("try { & \"$env:SystemRoot\\System32\\ie4uinit.exe\" -show } catch {}\n");
        }
        (Part::FolderIcons, true) => {
            let entries = [entry("HKLM", SHELL_ICONS, "3"), entry("HKLM", SHELL_ICONS, "4")];
            s.push_str(&format!("JgSave {backup} @({})\n", entries.join(", ")));
            let ico = ps_quote(&format!("{base}\\Iconos\\folder.ico,0"));
            s.push_str(&format!("JgSet {} {ico} 'String'\nJgSet {} {ico} 'String'\n", entry("HKLM", SHELL_ICONS, "3"), entry("HKLM", SHELL_ICONS, "4")));
        }
        (Part::FolderIcons, false) => {
            s.push_str(&format!("JgRestore {backup}\n"));
        }
    }
    s.push_str("'result=ok'\n");
    s
}

/// PowerShell printing which parts are on now: `{ sounds, cursors, icons, folderIcons }`.
pub fn status_script(dir: &Path) -> String {
    let base = ps_quote(&dir.display().to_string());
    format!(
        r#"{HELPERS}
$b = {base}
function JgIs($e) {{ $c = JgGet $e; return [bool]($c -and $c.v -and ([Environment]::ExpandEnvironmentVariables($c.v)).StartsWith($b, [StringComparison]::OrdinalIgnoreCase)) }}
ConvertTo-Json -Compress -InputObject ([ordered]@{{
  sounds = JgIs {}
  cursors = JgIs {}
  icons = JgIs {}
  folderIcons = JgIs {}
}})"#,
        entry("HKCU", r"AppEvents\Schemes\Apps\.Default\SystemAsterisk\.Current", ""),
        entry("HKCU", r"Control Panel\Cursors", "Arrow"),
        entry("HKCU", PC_ICON, ""),
        entry("HKLM", SHELL_ICONS, "3"),
    )
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ThemeStatus {
    pub sounds: bool,
    pub cursors: bool,
    pub icons: bool,
    pub folder_icons: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_has_every_file_the_scripts_use() {
        let zip = zip::ZipArchive::new(std::io::Cursor::new(MACOS_PACK)).unwrap();
        let names: Vec<&str> = zip.file_names().collect();
        for (_, _, f) in SOUNDS {
            assert!(names.contains(&format!("Sonidos/{f}").as_str()), "{f}");
        }
        for (_, f) in CURSORS {
            assert!(names.contains(&format!("Cursores/{f}").as_str()), "{f}");
        }
        for f in ["bin_empty.ico", "bin_full.ico", "pc.ico", "folder.ico"] {
            assert!(names.contains(&format!("Iconos/{f}").as_str()), "{f}");
        }
        assert!(names.iter().any(|n| n.contains("GPL-3.0")), "cursor license ships with the cursors");
    }

    #[test]
    fn extracts_and_skips_identical_files() {
        let dir = std::env::temp_dir().join(format!("jgr-theme-{}", std::process::id()));
        extract(&dir).unwrap();
        assert!(dir.join("Sonidos").join("Pop.wav").is_file());
        assert!(dir.join("Cursores").join("Pointer.cur").is_file());
        extract(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scripts_quote_paths_and_save_before_changing() {
        let dir = PathBuf::from(r"C:\Users\O'Neil\AppData\Local\JG Reboots\themes\macos");
        for p in Part::ALL {
            let on = script(p, &dir, true);
            assert!(on.contains("O''Neil"), "{p:?}");
            let save = on.find("JgSave ").unwrap();
            let first_set = on.find("\nJgSet ").unwrap();
            assert!(save < first_set, "{p:?}: backup first");
            assert!(script(p, &dir, false).contains("JgRestore "), "{p:?}");
            assert!(on.trim_end().ends_with("'result=ok'"));
        }
        let c = script(Part::Cursors, &dir, true);
        assert!(c.contains("SystemParametersInfo(0x57"));
        assert_eq!(c.matches("'ExpandString'").count(), CURSORS.len() + 1);
        assert!(script(Part::FolderIcons, &dir, true).contains("h = 'HKLM'"));
        assert!(!script(Part::Sounds, &dir, true).contains("h = 'HKLM'"));
        assert!(status_script(&dir).contains("folderIcons = JgIs"));
    }
}
