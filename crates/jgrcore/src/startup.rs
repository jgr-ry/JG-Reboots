//! Programs that start with Windows, and turning them off the way Task Manager does: the
//! `Run` value or the shortcut stays where it is, and a `StartupApproved` value next to it
//! says "disabled" (12 bytes: a little-endian state, 2 = on, 3 = off, then the FILETIME when
//! it was turned off). So Task Manager shows the same state and can undo it too.

use serde::{Deserialize, Serialize};

use crate::programs::ps_quote;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Location {
    /// HKCU\...\Run (this user).
    UserRun,
    /// HKLM\...\Run (everyone, 64-bit).
    MachineRun,
    /// HKLM\SOFTWARE\WOW6432Node\...\Run (everyone, 32-bit).
    MachineRun32,
    /// The user's Startup folder.
    UserFolder,
    /// The Startup folder for everyone.
    CommonFolder,
}

impl Location {
    pub fn admin(self) -> bool {
        matches!(self, Location::MachineRun | Location::MachineRun32 | Location::CommonFolder)
    }

    /// The `StartupApproved` key that holds this location's on/off state.
    pub fn approved_key(self) -> &'static str {
        match self {
            Location::UserRun => r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
            Location::MachineRun => r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
            Location::MachineRun32 => r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32",
            Location::UserFolder => r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
            Location::CommonFolder => r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupItem {
    pub location: Location,
    /// The Run value name, or the file name in the Startup folder.
    pub name: String,
    pub command: String,
    pub enabled: bool,
    /// From the program's file: its description and maker, when it could be read.
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub publisher: String,
    /// Where the program lives, to show its icon or folder.
    #[serde(default)]
    pub path: String,
}

/// Lists every entry, as JSON.
pub const LIST_SCRIPT: &str = r#"
function JgrOn([string]$ak, [string]$n) { try { $b = (Get-Item -LiteralPath $ak -ErrorAction Stop).GetValue($n); if ($b -is [byte[]] -and $b.Length -ge 1) { return (($b[0] -band 1) -eq 0) } } catch {}; return $true }
function JgrExe([string]$cmd) { $c = [Environment]::ExpandEnvironmentVariables($cmd.Trim()); if ($c.StartsWith('"')) { $e = $c.IndexOf('"', 1); if ($e -gt 1) { return $c.Substring(1, $e - 1) } }; $m = [regex]::Match($c, '^(.+?\.(exe|cmd|bat|com))(\s|$)', 'IgnoreCase'); if ($m.Success) { return $m.Groups[1].Value }; return ($c -split ' ')[0] }
function JgrItem($loc, $name, $cmd, $ak, $exe) {
  $d = ''; $p = ''
  try { if ($exe -and (Test-Path -LiteralPath $exe -PathType Leaf)) { $vi = (Get-Item -LiteralPath $exe -ErrorAction Stop).VersionInfo; $d = "$($vi.FileDescription)".Trim(); $p = "$($vi.CompanyName)".Trim() } } catch {}
  [ordered]@{ location = $loc; name = "$name"; command = "$cmd"; enabled = (JgrOn $ak $name); description = $d; publisher = $p; path = "$exe" }
}
$out = New-Object System.Collections.ArrayList
$runs = @(
  @('userRun', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'),
  @('machineRun', 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run', 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'),
  @('machineRun32', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run', 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32')
)
foreach ($r in $runs) {
  try {
    $k = Get-Item -LiteralPath $r[1] -ErrorAction Stop
    foreach ($n in $k.GetValueNames()) { if (-not $n) { continue }; $cmd = "$($k.GetValue($n))"; if (-not $cmd.Trim()) { continue }; [void]$out.Add((JgrItem $r[0] $n $cmd $r[2] (JgrExe $cmd))) }
  } catch {}
}
$sh = $null; try { $sh = New-Object -ComObject WScript.Shell } catch {}
$folders = @(
  @('userFolder', [Environment]::GetFolderPath('Startup'), 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder'),
  @('commonFolder', [Environment]::GetFolderPath('CommonStartup'), 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder')
)
foreach ($f in $folders) {
  try {
    foreach ($i in @(Get-ChildItem -LiteralPath $f[1] -File -Force -ErrorAction Stop)) {
      if ($i.Name -ieq 'desktop.ini') { continue }
      $exe = $i.FullName; $cmd = $i.FullName
      if ($i.Extension -ieq '.lnk' -and $sh) { try { $l = $sh.CreateShortcut($i.FullName); if ($l.TargetPath) { $exe = $l.TargetPath; $cmd = ("`"$($l.TargetPath)`" $($l.Arguments)").Trim() } } catch {} }
      [void]$out.Add((JgrItem $f[0] $i.Name $cmd $f[2] $exe))
    }
  } catch {}
}
ConvertTo-Json -InputObject @($out) -Depth 4 -Compress
"#;

/// Whether a name is something a Run value or a file in the Startup folder can be called.
pub fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 260 && !name.chars().any(char::is_control)
}

/// PowerShell that turns one entry on or off.
pub fn set_script(location: Location, name: &str, enable: bool) -> String {
    let key = ps_quote(location.approved_key());
    let bytes = if enable {
        "([byte[]](2,0,0,0,0,0,0,0,0,0,0,0))".to_string()
    } else {
        "([byte[]](3,0,0,0) + [BitConverter]::GetBytes([DateTime]::UtcNow.ToFileTimeUtc()))".to_string()
    };
    format!(
        "$k = {key}; if (-not (Test-Path -LiteralPath $k)) {{ New-Item -Path $k -Force | Out-Null }}; New-ItemProperty -LiteralPath $k -Name {} -PropertyType Binary -Value {bytes} -Force | Out-Null",
        ps_quote(name)
    )
}

/// Reads [`LIST_SCRIPT`]'s output.
pub fn parse(v: serde_json::Value) -> Vec<StartupItem> {
    let v = if v.is_object() { serde_json::Value::Array(vec![v]) } else { v };
    let mut items: Vec<StartupItem> = v.as_array().map(|a| a.iter().filter_map(|x| serde_json::from_value(x.clone()).ok()).collect()).unwrap_or_default();
    items.sort_by_key(|i| (!i.enabled, display_name(i).to_lowercase()));
    items
}

/// What to call it: the file's description, else the entry name without `.lnk`.
pub fn display_name(i: &StartupItem) -> String {
    if !i.description.is_empty() {
        i.description.clone()
    } else {
        i.name.trim_end_matches(".lnk").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_sorts() {
        let v = serde_json::json!([
            {"location":"userRun","name":"Discord","command":"\"C:\\x\\Update.exe\" --processStart Discord.exe","enabled":false,"description":"","publisher":"Discord Inc.","path":"C:\\x\\Update.exe"},
            {"location":"machineRun32","name":"SecurityHealth","command":"x","enabled":true,"description":"Windows Security","publisher":"Microsoft","path":""},
            {"location":"bogus","name":"x","command":"x","enabled":true}
        ]);
        let items = parse(v);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "SecurityHealth");
        assert!(!items[1].enabled);
        assert_eq!(parse(serde_json::json!({"location":"userFolder","name":"A.lnk","command":"","enabled":true})).len(), 1);
    }

    #[test]
    fn set_script_quotes_the_name() {
        let s = set_script(Location::UserRun, "it's", false);
        assert!(s.contains("-Name 'it''s'"));
        assert!(s.contains("StartupApproved\\Run'"));
        assert!(s.contains("[byte[]](3,0,0,0)"));
        // In argument mode a bare `[byte[]](…)` would be a string: the value must be in parentheses.
        let on = set_script(Location::MachineRun32, "x", true);
        assert!(on.contains("Run32") && on.contains("-Value ([byte[]](2,0,0,0,0,0,0,0,0,0,0,0))"));
        assert!(s.contains("-Value ([byte[]](3,0,0,0) + "));
        assert!(Location::CommonFolder.admin() && !Location::UserFolder.admin());
        assert!(!valid_name(" ") && !valid_name("a\nb") && valid_name("OneDrive"));
    }
}
