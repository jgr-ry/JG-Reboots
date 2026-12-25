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
/// Reads the values saved in a backup, only the ones in `$allowed` (the file is in a folder
/// any program of the user can write to). Never touches the registry. The JSON goes through a
/// variable: Windows PowerShell 5.1 would hand over the whole list as one item in `@(...)`.
const READ_SAVED: &str = r#"
function JgRead($file, $allowed) {
  $saved = ConvertFrom-Json -InputObject (Get-Content -LiteralPath $file -Raw)
  foreach ($i in $saved) { foreach ($a in $allowed) { if ($i.h -eq $a.h -and $i.s -eq $a.s -and $i.n -eq $a.n) { $i; break } } }
}
"#;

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
function JgRestore($file, $allowed) {
  if (-not (Test-Path -LiteralPath $file)) { return }
  foreach ($i in @(JgRead $file $allowed)) { if ($null -eq $i.v) { JgDel $i } else { JgSet $i $i.v $i.t } }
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

/// The registry values a part changes: saved before turning it on, put back when turning it off.
fn entries(part: Part) -> String {
    let v: Vec<String> = match part {
        Part::Sounds => {
            SOUNDS.iter().map(|(a, e, _)| entry("HKCU", &format!(r"AppEvents\Schemes\Apps\{a}\{e}\.Current"), "")).chain([entry("HKCU", r"AppEvents\Schemes", "")]).collect()
        }
        Part::Cursors => CURSORS.iter().map(|(n, _)| *n).chain(["", "Scheme Source"]).map(|n| entry("HKCU", r"Control Panel\Cursors", n)).collect(),
        Part::Icons => vec![entry("HKCU", RECYCLE_ICON, ""), entry("HKCU", RECYCLE_ICON, "Full"), entry("HKCU", RECYCLE_ICON, "Empty"), entry("HKCU", PC_ICON, "")],
        Part::FolderIcons => vec![entry("HKLM", SHELL_ICONS, "3"), entry("HKLM", SHELL_ICONS, "4")],
    };
    format!("@({})", v.join(", "))
}

/// PowerShell that turns one part on or off. `dir` is where the pack was unpacked.
pub fn script(part: Part, dir: &Path, enable: bool) -> String {
    let base = dir.display().to_string();
    let backup = ps_quote(&format!("{base}\\backup-{}.json", part.key()));
    let file = |folder: &str, f: &str| ps_quote(&format!("{base}\\{folder}\\{f}"));
    let mut s = format!("{READ_SAVED}{HELPERS}");
    let entries = entries(part);
    match (part, enable) {
        (Part::Sounds, true) => {
            s.push_str(&format!("JgSave {backup} {entries}\n"));
            for (a, e, f) in SOUNDS {
                let p = file("Sonidos", f);
                s.push_str(&format!("JgSet {} {p} 'String'\n", entry("HKCU", &format!(r"AppEvents\Schemes\Apps\{a}\{e}\.Current"), "")));
                s.push_str(&format!("JgSet {} {p} 'String'\n", entry("HKCU", &format!(r"AppEvents\Schemes\Apps\{a}\{e}\{SOUND_SCHEME}"), "")));
            }
            s.push_str(&format!("JgSet {} {} 'String'\n", entry("HKCU", &format!(r"AppEvents\Schemes\Names\{SOUND_SCHEME}"), ""), ps_quote("macOS")));
            s.push_str(&format!("JgSet {} '{SOUND_SCHEME}' 'String'\n", entry("HKCU", r"AppEvents\Schemes", "")));
        }
        (Part::Sounds, false) => {
            s.push_str(&format!("JgRestore {backup} {entries}\n"));
            s.push_str(&format!("Remove-Item -LiteralPath 'HKCU:\\AppEvents\\Schemes\\Names\\{SOUND_SCHEME}' -Recurse -Force -ErrorAction SilentlyContinue\n"));
            for (a, e, _) in SOUNDS {
                s.push_str(&format!(
                    "Remove-Item -LiteralPath {} -Recurse -Force -ErrorAction SilentlyContinue\n",
                    ps_quote(&format!(r"HKCU:\AppEvents\Schemes\Apps\{a}\{e}\{SOUND_SCHEME}"))
                ));
            }
        }
        (Part::Cursors, true) => {
            let files: Vec<(&str, String)> = CURSORS.iter().map(|(n, f)| (*n, format!("{base}\\Cursores\\{f}"))).collect();
            push_cursors(&mut s, &backup, SCHEME, &files);
        }
        (Part::Cursors, false) => {
            s.push_str(&format!("JgRestore {backup} {entries}\n"));
            s.push_str(&format!("JgDel {}\n", entry("HKCU", r"Control Panel\Cursors\Schemes", SCHEME)));
            s.push_str(SPI_CURSORS);
        }
        (Part::Icons, true) => {
            s.push_str(&format!("JgSave {backup} {entries}\n"));
            let ico = |f: &str| ps_quote(&format!("{base}\\Iconos\\{f},0"));
            s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", RECYCLE_ICON, ""), ico("bin_empty.ico")));
            s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", RECYCLE_ICON, "Empty"), ico("bin_empty.ico")));
            s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", RECYCLE_ICON, "Full"), ico("bin_full.ico")));
            s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", PC_ICON, ""), ico("pc.ico")));
            s.push_str("try { & \"$env:SystemRoot\\System32\\ie4uinit.exe\" -show } catch {}\n");
        }
        (Part::Icons, false) => {
            s.push_str(&format!("JgRestore {backup} {entries}\n"));
            s.push_str("try { & \"$env:SystemRoot\\System32\\ie4uinit.exe\" -show } catch {}\n");
        }
        (Part::FolderIcons, true) => {
            s.push_str(&format!("JgSave {backup} {entries}\n"));
            let ico = ps_quote(&format!("{base}\\Iconos\\folder.ico,0"));
            s.push_str(&format!("JgSet {} {ico} 'String'\nJgSet {} {ico} 'String'\n", entry("HKLM", SHELL_ICONS, "3"), entry("HKLM", SHELL_ICONS, "4")));
        }
        (Part::FolderIcons, false) => {
            s.push_str(&format!("JgRestore {backup} {entries}\n"));
        }
    }
    s.push_str("'result=ok'\n");
    s
}

/// Writes a cursor scheme: each role's file, the scheme in the list of schemes, its name as
/// the current one, and tells Windows to reload. What was there is saved once in `backup`.
fn push_cursors(s: &mut String, backup: &str, scheme: &str, files: &[(&str, String)]) {
    s.push_str(&format!("JgSave {backup} {}\n", entries(Part::Cursors)));
    let mut list = Vec::new();
    for (role, _) in CURSORS {
        let path = files.iter().find(|(r, _)| r == role).map(|(_, p)| p.as_str()).unwrap_or("");
        list.push(path.to_string());
        s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", r"Control Panel\Cursors", role), ps_quote(path)));
    }
    s.push_str(&format!("JgSet {} {} 'ExpandString'\n", entry("HKCU", r"Control Panel\Cursors\Schemes", scheme), ps_quote(&list.join(","))));
    s.push_str(&format!("JgSet {} {} 'String'\n", entry("HKCU", r"Control Panel\Cursors", ""), ps_quote(scheme)));
    s.push_str(&format!("JgSet {} 1 'DWord'\n", entry("HKCU", r"Control Panel\Cursors", "Scheme Source")));
    s.push_str(SPI_CURSORS);
}

// ── The user's own cursor packs ──────────────────────────────────────────

/// A cursor pack the user already has: a folder with the `install.inf` Windows' "Install"
/// uses (the usual way packs from DeviantArt and the like come). JG Reboots never ships
/// these; it copies them from where the user keeps them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorPack {
    /// The scheme name the pack gives itself.
    pub name: String,
    /// The folder with its `install.inf`.
    pub dir: PathBuf,
    /// For each role in [`CURSORS`] order, the file in `dir` ("" when the pack leaves it out).
    pub files: Vec<String>,
}

/// Biggest cursor file we copy: animated 128 px cursors are well under this.
const MAX_CURSOR_FILE: u64 = 8 * 1024 * 1024;

/// Reads a cursor `.inf`: the scheme name and, for each role, a file name. The scheme line
/// (`HKCU,"Control Panel\Cursors\Schemes",...`) lists the 17 files in Windows' order, through
/// `%names%` defined in `[Strings]`.
pub fn parse_cursor_inf(text: &str) -> Option<(String, Vec<String>)> {
    let mut strings = std::collections::HashMap::new();
    let mut section = String::new();
    let mut scheme_line = None;
    for raw in text.lines() {
        let line = strip_inf_comment(raw).trim().to_string();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        if section == "strings" {
            if let Some((k, v)) = line.split_once('=') {
                strings.insert(k.trim().to_ascii_lowercase(), v.trim().trim_matches('"').to_string());
            }
        } else if line.to_ascii_lowercase().contains(r"control panel\cursors\schemes") {
            scheme_line = Some(line);
        }
    }
    let fields = split_inf_fields(&scheme_line?);
    let expand = |v: &str| -> String {
        let mut out = String::new();
        let mut parts = v.split('%');
        if let Some(first) = parts.next() {
            out.push_str(first);
        }
        let rest: Vec<&str> = parts.collect();
        let mut i = 0;
        while i < rest.len() {
            // Odd pieces are %names%; %10% (the Windows folder) and unknown names expand to "".
            let name = rest[i].to_ascii_lowercase();
            out.push_str(strings.get(&name).map(String::as_str).unwrap_or(""));
            if let Some(lit) = rest.get(i + 1) {
                out.push_str(lit);
            }
            i += 2;
        }
        out
    };
    let name = expand(fields.get(2)?).trim().to_string();
    let list = expand(fields.get(4)?);
    let files: Vec<String> = list.split(',').map(|p| p.trim().rsplit(['\\', '/']).next().unwrap_or("").to_string()).collect();
    if name.is_empty() || files.len() < 2 || files[0].is_empty() {
        return None;
    }
    let mut files = files;
    files.resize(CURSORS.len(), String::new());
    Some((name, files))
}

fn strip_inf_comment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

/// Splits an INF line on commas outside quotes, without the quotes.
fn split_inf_fields(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(String::new()),
            _ => out.last_mut().unwrap().push(c),
        }
    }
    out.into_iter().map(|f| f.trim().to_string()).collect()
}

/// Reads the pack in `dir` (its `install.inf`, or the only other `.inf`). File names are
/// matched without case, like Windows does; a role whose file is missing is left out.
pub fn read_cursor_pack(dir: &Path) -> Result<CursorPack> {
    let entries: Vec<std::fs::DirEntry> = std::fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    let names: Vec<String> = entries.iter().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    let infs: Vec<&String> = names.iter().filter(|n| n.to_ascii_lowercase().ends_with(".inf")).collect();
    let inf = infs
        .iter()
        .find(|n| n.eq_ignore_ascii_case("install.inf"))
        .or_else(|| if infs.len() == 1 { infs.first() } else { None })
        .ok_or_else(|| Error::Other("no install.inf".into()))?;
    let bytes = std::fs::read(dir.join(inf.as_str()))?;
    let text = decode_inf(&bytes);
    let (name, wanted) = parse_cursor_inf(&text).ok_or_else(|| Error::Other("not a cursor pack".into()))?;
    let files: Vec<String> = wanted
        .iter()
        .map(|w| {
            if w.is_empty() {
                return String::new();
            }
            let lower = w.to_ascii_lowercase();
            if !(lower.ends_with(".cur") || lower.ends_with(".ani")) {
                return String::new();
            }
            names.iter().find(|n| n.eq_ignore_ascii_case(w)).cloned().unwrap_or_default()
        })
        .collect();
    if files[0].is_empty() {
        return Err(Error::Other("the pack has no arrow cursor".into()));
    }
    Ok(CursorPack { name, dir: dir.to_path_buf(), files })
}

/// INF files are UTF-16 (with a BOM) or ANSI.
fn decode_inf(b: &[u8]) -> String {
    if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    String::from_utf8(b.to_vec()).unwrap_or_else(|_| b.iter().map(|&c| c as char).collect())
}

/// Every cursor pack under `root` (itself and up to three folder levels down), by name.
pub fn find_cursor_packs(root: &Path) -> Vec<CursorPack> {
    fn walk(dir: &Path, depth: u32, out: &mut Vec<CursorPack>) {
        if let Ok(p) = read_cursor_pack(dir) {
            out.push(p);
        }
        if depth == 0 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok()).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect();
        dirs.sort();
        for d in dirs {
            walk(&d, depth - 1, out);
        }
    }
    let mut out = Vec::new();
    walk(root, 3, &mut out);
    out.sort_by_key(|p| p.name.to_lowercase());
    out.dedup_by(|a, b| a.name == b.name && a.files == b.files);
    out
}

/// A folder name from a scheme name: letters, digits, spaces and `-_.()` only.
fn safe_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || " -_.()".contains(c) { c } else { '_' }).collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() {
        "cursors".into()
    } else {
        s.chars().take(80).collect()
    }
}

/// Copies the pack's cursors to `themes_dir\cursors\<name>` (where they stay while in use)
/// and returns the PowerShell that applies it. Undo is the same as for the macOS cursors.
pub fn install_cursor_pack(pack: &CursorPack, themes_dir: &Path, backup_dir: &Path) -> Result<String> {
    let dest = themes_dir.join("cursors").join(safe_name(&pack.name));
    std::fs::create_dir_all(&dest)?;
    std::fs::create_dir_all(backup_dir)?;
    let mut files = Vec::new();
    for ((role, _), f) in CURSORS.iter().zip(&pack.files) {
        if f.is_empty() {
            continue;
        }
        let src = pack.dir.join(f);
        let meta = std::fs::metadata(&src)?;
        if !meta.is_file() || meta.len() > MAX_CURSOR_FILE {
            return Err(Error::Other(format!("{f}: not a cursor file")));
        }
        let out = dest.join(f);
        let bytes = std::fs::read(&src)?;
        if std::fs::read(&out).ok().as_deref() != Some(bytes.as_slice()) {
            std::fs::write(&out, bytes)?;
        }
        files.push((*role, out.display().to_string()));
    }
    let backup = ps_quote(&format!("{}\\backup-{}.json", backup_dir.display(), Part::Cursors.key()));
    let mut s = String::from(HELPERS);
    push_cursors(&mut s, &backup, &pack.name, &files);
    s.push_str("'result=ok'\n");
    Ok(s)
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
  cursorScheme = $(if ($c = JgGet {}) {{ $c.v }} else {{ $null }})
}})"#,
        entry("HKCU", r"AppEvents\Schemes\Apps\.Default\SystemAsterisk\.Current", ""),
        entry("HKCU", r"Control Panel\Cursors", "Arrow"),
        entry("HKCU", PC_ICON, ""),
        entry("HKLM", SHELL_ICONS, "3"),
        entry("HKCU", r"Control Panel\Cursors", ""),
    )
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ThemeStatus {
    pub sounds: bool,
    pub cursors: bool,
    pub icons: bool,
    pub folder_icons: bool,
    /// The name of the cursor scheme in use ("" or absent for Windows' own).
    pub cursor_scheme: Option<String>,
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

    const SAMPLE_INF: &str = "[Version]\r\nsignature=\"$CHICAGO$\"\r\n\r\n[DefaultInstall]\r\nAddReg = Scheme.Reg\r\n\r\n[Scheme.Reg]\r\nHKCU,\"Control Panel\\Cursors\\Schemes\",\"%SCHEME_NAME%\",,\"%10%\\%CUR_DIR%\\%pointer%,%10%\\%CUR_DIR%\\%help%,%10%\\%CUR_DIR%\\%work%,%10%\\%CUR_DIR%\\%busy%\"\r\n; a comment, with \"quotes\"\r\n\r\n[Strings]\r\nCUR_DIR\t= \"Cursors\\My Pack\"\r\nSCHEME_NAME\t= \"My Pack (Shadow)\"\r\npointer\t\t= \"arrowS.cur\"\r\nhelp\t\t= \"helpS.cur\"\r\nwork\t\t= \"waitS.ani\"\r\nbusy            = \"busyS.ani\"\r\n";

    #[test]
    fn reads_a_cursor_inf() {
        let (name, files) = parse_cursor_inf(SAMPLE_INF).unwrap();
        assert_eq!(name, "My Pack (Shadow)");
        assert_eq!(files.len(), CURSORS.len());
        assert_eq!(&files[..4], ["arrowS.cur", "helpS.cur", "waitS.ani", "busyS.ani"]);
        assert!(files[4..].iter().all(String::is_empty));
        assert!(parse_cursor_inf("[Strings]\nx=1").is_none());
    }

    #[test]
    fn finds_and_installs_a_pack() {
        let root = std::env::temp_dir().join(format!("jgr-cursors-{}", std::process::id()));
        let pack = root.join("Packs").join("With Shadow");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join("install.inf"), SAMPLE_INF).unwrap();
        std::fs::write(pack.join("install (Reverse Link).inf"), "junk").unwrap();
        // Windows matches names without case: the pack lists waitS.ani, the file is WaitS.ani.
        for f in ["arrowS.cur", "helpS.cur", "WaitS.ani"] {
            std::fs::write(pack.join(f), b"cur").unwrap();
        }
        let found = find_cursor_packs(&root);
        assert_eq!(found.len(), 1);
        let p = &found[0];
        assert_eq!(p.name, "My Pack (Shadow)");
        assert_eq!(&p.files[..4], ["arrowS.cur", "helpS.cur", "WaitS.ani", ""]);
        let themes = root.join("themes");
        let script = install_cursor_pack(p, &themes, &themes.join("macos")).unwrap();
        assert!(themes.join("cursors").join("My Pack (Shadow)").join("WaitS.ani").is_file());
        assert!(script.contains("My Pack (Shadow)") && script.contains("JgSave") && script.contains("backup-cursors.json"));
        assert!(script.find("\nJgSave ").unwrap() < script.find("\nJgSet @").unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// What an undo would put back, read by Windows PowerShell from a saved backup. Only
    /// [`READ_SAVED`] runs: nothing here can touch the registry.
    #[cfg(windows)]
    fn read_saved(allowed: &[String], saved: &str) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("backup.json");
        std::fs::write(&file, saved).unwrap();
        let s = format!("{READ_SAVED}\nforeach ($i in JgRead {} @({})) {{ \"$($i.s)|$($i.n)|$($i.v)\" }}\n", ps_quote(&file.display().to_string()), allowed.join(", "));
        assert!(!s.contains("CreateSubKey") && !s.contains("DeleteValue"));
        let (code, out) = crate::proc::powershell_output(&s, std::time::Duration::from_secs(60), &crate::CancelToken::new()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(code, 0, "{out}");
        out.lines().map(str::to_string).collect()
    }

    #[cfg(windows)]
    #[test]
    fn undo_reads_back_every_saved_value() {
        let allowed = [entry("HKCU", "K", "Arrow"), entry("HKCU", "K", "Pin")];
        let saved = r#"[{"h":"HKCU","s":"K","n":"Arrow","v":"C:\\a.cur","t":"ExpandString"},{"h":"HKCU","s":"K","n":"Pin","v":null,"t":null}]"#;
        assert_eq!(read_saved(&allowed, saved), [r"K|Arrow|C:\a.cur", "K|Pin|"]);
        // One value only.
        assert_eq!(read_saved(&allowed, r#"[{"h":"HKCU","s":"K","n":"Pin","v":"x","t":"String"}]"#), ["K|Pin|x"]);
    }

    #[cfg(windows)]
    #[test]
    fn undo_only_takes_the_parts_own_values() {
        let allowed = [entry("HKLM", "K", "3")];
        let saved = r#"[{"h":"HKLM","s":"K","n":"3","v":null,"t":null},{"h":"HKLM","s":"Other","n":"3","v":"x","t":"String"},{"h":"HKCU","s":"K","n":"3","v":"x","t":"String"}]"#;
        assert_eq!(read_saved(&allowed, saved), ["K|3|"]);
    }

    /// Every script is valid PowerShell: parsed, never run.
    #[cfg(windows)]
    #[test]
    fn scripts_parse() {
        let dir = tempfile::tempdir().unwrap();
        for p in Part::ALL {
            for on in [true, false] {
                std::fs::write(dir.path().join(format!("{}-{on}.ps1", p.key())), script(p, Path::new(r"C:\x"), on)).unwrap();
            }
        }
        let s = format!(
            "foreach ($f in Get-ChildItem -LiteralPath {} -Filter *.ps1) {{ $e = $null; [void][Management.Automation.Language.Parser]::ParseFile($f.FullName, [ref]$null, [ref]$e); foreach ($x in $e) {{ \"$($f.Name): $x\" }} }}",
            ps_quote(&dir.path().display().to_string())
        );
        let (_, out) = crate::proc::powershell_output(&s, std::time::Duration::from_secs(60), &crate::CancelToken::new()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(out.trim(), "");
    }
}
