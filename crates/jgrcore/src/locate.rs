//! Where an installed catalog app is: its folder, its program, its Start menu entry. winget
//! doesn't say where it put things, so this looks where Windows keeps track of them: the
//! Start menu (`Get-StartApps` and its shortcuts), the programs list (`Uninstall` keys:
//! `InstallLocation`, `DisplayIcon`) and winget's own folder for portable packages.
//! Names are matched loosely ("VLC" ↔ "VLC media player"), best match first.

use serde::{Deserialize, Serialize};

use crate::{
    catalog::{App, Source},
    programs::ps_quote,
};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppLocation {
    /// Catalog app id.
    pub id: String,
    /// The folder it is installed in.
    pub folder: Option<String>,
    /// Its main program.
    pub exe: Option<String>,
    /// Its Start menu id (AUMID or Windows' known-folder path): opens it like the Start menu.
    pub app_id: Option<String>,
    /// Its Start menu shortcut.
    pub shortcut: Option<String>,
}

impl AppLocation {
    pub fn found(&self) -> bool {
        self.folder.is_some() || self.exe.is_some() || self.app_id.is_some()
    }
}

#[derive(Serialize)]
struct Wanted<'a> {
    id: &'a str,
    name: &'a str,
    /// The last part of the winget id ("VideoLAN.VLC" → "VLC"), a second name to try.
    alt: String,
    winget: String,
}

const SCRIPT: &str = r#"
function JgrN([string]$s) { if (-not $s) { return '' }; return ($s.ToLowerInvariant() -replace '[^a-z0-9]', '') }
function JgrScore([string]$cand, [string]$want) {
  if (-not $cand -or $want.Length -lt 2) { return 0 }
  if ($cand -eq $want) { return 3 }
  if ($cand.StartsWith($want)) { return 2 }
  if ($want.Length -ge 4 -and $cand.Length -ge 4 -and $want.StartsWith($cand)) { return 2 }
  if ($want.Length -ge 4 -and $cand.Contains($want)) { return 1 }
  return 0
}
function JgrBest($items, [string]$want) {
  $best = $null; $bs = 0
  foreach ($i in $items) {
    $s = JgrScore $i.n $want
    if ($s -gt $bs -or ($s -gt 0 -and $s -eq $bs -and $i.n.Length -lt $best.n.Length)) { $best = $i; $bs = $s }
  }
  return $best
}
function JgrFile([string]$p) { if (-not $p) { return $null }; $p = [Environment]::ExpandEnvironmentVariables($p.Trim().Trim('"')); $p = ($p -replace ',\s*-?\d+$', '').Trim('"'); if ($p -match '\.exe$' -and (Test-Path -LiteralPath $p -PathType Leaf)) { return $p }; return $null }

$start = @()
try { $start = @(Get-StartApps | ForEach-Object { [pscustomobject]@{ n = (JgrN $_.Name); appId = "$($_.AppID)" } }) } catch {}
$sh = $null; try { $sh = New-Object -ComObject WScript.Shell } catch {}
$links = @()
foreach ($root in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('CommonPrograms'))) {
  foreach ($l in @(Get-ChildItem -LiteralPath $root -Filter '*.lnk' -Recurse -File -ErrorAction SilentlyContinue)) {
    $t = ''; if ($sh) { try { $t = $sh.CreateShortcut($l.FullName).TargetPath } catch {} }
    if ($l.BaseName -match '(?i)uninstall|desinstalar|readme|help|website|manual') { continue }
    $links += [pscustomobject]@{ n = (JgrN $l.BaseName); path = $l.FullName; target = $t }
  }
}
$reg = @()
foreach ($k in @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*')) {
  foreach ($e in @(Get-ItemProperty -Path $k -ErrorAction SilentlyContinue)) {
    if (-not $e.DisplayName -or $e.SystemComponent -eq 1) { continue }
    $reg += [pscustomobject]@{ n = (JgrN $e.DisplayName); location = "$($e.InstallLocation)"; icon = "$($e.DisplayIcon)" }
  }
}
$pkgRoot = Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages'

$out = foreach ($a in $apps) {
  $want = JgrN $a.name; $alt = JgrN $a.alt
  $s = JgrBest $start $want; if (-not $s -and $alt) { $s = JgrBest $start $alt }
  $l = JgrBest $links $want; if (-not $l -and $alt) { $l = JgrBest $links $alt }
  $r = JgrBest $reg $want; if (-not $r -and $alt) { $r = JgrBest $reg $alt }
  $exe = $null; $folder = $null
  if ($l) { $exe = JgrFile $l.target }
  if (-not $exe -and $r) { $exe = JgrFile $r.icon }
  if ($r -and $r.location) { $loc = [Environment]::ExpandEnvironmentVariables($r.location.Trim().Trim('"')); if (Test-Path -LiteralPath $loc -PathType Container) { $folder = $loc.TrimEnd('\') } }
  if (-not $folder -and $exe) { $folder = Split-Path -Parent $exe }
  if (-not $folder -and $a.winget -and (Test-Path -LiteralPath $pkgRoot)) {
    $p = @(Get-ChildItem -LiteralPath $pkgRoot -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -like ($a.winget + '_*') } | Select-Object -First 1)
    if ($p.Count) { $folder = $p[0].FullName; if (-not $exe) { $exe = @(Get-ChildItem -LiteralPath $folder -Filter '*.exe' -File -ErrorAction SilentlyContinue | Select-Object -First 1 | ForEach-Object { $_.FullName })[0] } }
  }
  [ordered]@{ id = $a.id; folder = $folder; exe = $exe; appId = $(if ($s) { $s.appId } else { $null }); shortcut = $(if ($l) { $l.path } else { $null }) }
}
ConvertTo-Json -InputObject @($out) -Compress
"#;

/// The PowerShell that looks for these apps (only catalog apps: names come from the catalog).
pub fn script(apps: &[&App]) -> String {
    let wanted: Vec<Wanted> = apps
        .iter()
        .map(|a| {
            let winget = match &a.source {
                Source::Winget { id, .. } => id.clone(),
                _ => String::new(),
            };
            let alt = winget.rsplit('.').next().filter(|s| s.chars().any(|c| c.is_ascii_alphabetic())).unwrap_or_default().to_string();
            Wanted {
                id: &a.id,
                name: match &a.source {
                    Source::TauriUpdater { display_name, .. } | Source::GithubRelease { display_name, .. } => display_name,
                    _ => &a.name,
                },
                alt,
                winget,
            }
        })
        .collect();
    let json = serde_json::to_string(&wanted).unwrap_or_else(|_| "[]".into());
    // Not @(...): Windows PowerShell 5.1 would wrap the whole array as one item.
    format!("$apps = ConvertFrom-Json -InputObject {}\n{SCRIPT}", ps_quote(&json))
}

pub fn parse(v: serde_json::Value) -> Vec<AppLocation> {
    let v = if v.is_object() { serde_json::Value::Array(vec![v]) } else { v };
    v.as_array().map(|a| a.iter().filter_map(|x| serde_json::from_value(x.clone()).ok()).collect()).unwrap_or_default()
}

/// A file name for a desktop shortcut: the app's name without what Windows forbids.
pub fn shortcut_file_name(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()).collect();
    let clean = clean.trim().trim_end_matches('.').to_string();
    format!("{}.lnk", if clean.is_empty() { "App".into() } else { clean })
}

/// PowerShell that puts a shortcut to the app on the desktop: a copy of its Start menu
/// shortcut when it has one, otherwise one to its program or to its Start menu id.
pub fn desktop_shortcut_script(name: &str, loc: &AppLocation) -> Option<String> {
    let file = ps_quote(&shortcut_file_name(name));
    let head = format!("$d = Join-Path ([Environment]::GetFolderPath('Desktop')) {file}\n");
    if let Some(s) = &loc.shortcut {
        return Some(format!("{head}Copy-Item -LiteralPath {} -Destination $d -Force\n$d", ps_quote(s)));
    }
    let (target, args, dir) = if let Some(exe) = &loc.exe {
        (ps_quote(exe), "''".to_string(), loc.folder.as_deref().map(ps_quote).unwrap_or_else(|| "''".into()))
    } else if let Some(id) = &loc.app_id {
        ("\"$env:SystemRoot\\explorer.exe\"".to_string(), ps_quote(&format!("shell:AppsFolder\\{id}")), "''".to_string())
    } else {
        return None;
    };
    Some(format!(
        "{head}$l = (New-Object -ComObject WScript.Shell).CreateShortcut($d); $l.TargetPath = {target}; $l.Arguments = {args}; if ({dir}) {{ $l.WorkingDirectory = {dir} }}; $l.Save()\n$d"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;

    #[test]
    fn script_carries_the_apps_safely() {
        let c = Catalog::bundled().unwrap();
        let apps: Vec<&App> = ["vlc", "notepadpp", "astra-zip"].iter().map(|id| c.app(id).unwrap()).collect();
        let s = script(&apps);
        assert!(s.starts_with("$apps = ConvertFrom-Json -InputObject '["));
        assert!(s.contains("\"alt\":\"VLC\"") || s.contains("\"winget\":\"VideoLAN.VLC\""));
        assert!(s.contains("Get-StartApps") && s.contains("ConvertTo-Json -InputObject @($out)"));
        assert_eq!(s.matches('{').count(), s.matches('}').count());
    }

    #[test]
    fn parses_one_or_many() {
        let one = parse(serde_json::json!({"id":"vlc","folder":"C:\\Program Files\\VideoLAN\\VLC","exe":null,"appId":"VideoLAN.VLC","shortcut":null}));
        assert_eq!(one.len(), 1);
        assert!(one[0].found());
        let none = parse(serde_json::json!([{"id":"x","folder":null,"exe":null,"appId":null,"shortcut":null}]));
        assert!(!none[0].found());
    }

    #[test]
    fn desktop_shortcuts() {
        assert_eq!(shortcut_file_name("Notepad++"), "Notepad++.lnk");
        assert_eq!(shortcut_file_name("A: B/C?"), "A BC.lnk");
        let loc = AppLocation { id: "vlc".into(), shortcut: Some(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\VLC's.lnk".into()), ..Default::default() };
        let s = desktop_shortcut_script("VLC", &loc).unwrap();
        assert!(s.contains("Copy-Item -LiteralPath 'C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\VLC''s.lnk'"));
        let store = AppLocation { id: "wt".into(), app_id: Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into()), ..Default::default() };
        assert!(desktop_shortcut_script("Terminal", &store).unwrap().contains("shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"));
        assert!(desktop_shortcut_script("X", &AppLocation::default()).is_none());
    }
}
