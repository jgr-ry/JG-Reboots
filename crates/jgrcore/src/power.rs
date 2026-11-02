//! Power plans and hibernation. Plans are chosen with `powercfg /setactive`, never reset with
//! `/restoredefaultschemes` (that would delete the user's own plans); going back is just
//! choosing the previous plan again.

use serde::{Deserialize, Serialize};

/// Windows' built-in plans.
pub const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const ULTIMATE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
pub const SAVER: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PowerPlan {
    pub guid: String,
    pub name: String,
    pub active: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PowerInfo {
    pub plans: Vec<PowerPlan>,
    /// hiberfil.sys exists (Hibernate and fast startup possible).
    pub hibernation: bool,
    /// Has a battery: plans that burn more power matter more.
    pub laptop: bool,
    /// Size of RAM: about what hibernation keeps on disk.
    pub hiberfile_bytes: u64,
}

pub const READ_SCRIPT: &str = r#"
$plans = @()
try { $plans = @(Get-CimInstance -Namespace root\cimv2\power -ClassName Win32_PowerPlan -ErrorAction Stop | ForEach-Object { [ordered]@{ guid = ("$($_.InstanceID)" -replace '^.*\{|\}.*$', '').ToLower(); name = "$($_.ElementName)"; active = [bool]$_.IsActive } }) } catch {}
if (-not $plans.Count) {
  $active = ''
  try { $m = [regex]::Match((powercfg.exe /getactivescheme | Out-String), '[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}'); if ($m.Success) { $active = $m.Value.ToLower() } } catch {}
  $plans = @(powercfg.exe /list | ForEach-Object { $m = [regex]::Match("$_", '([0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12})\s+\((.*)\)'); if ($m.Success) { [ordered]@{ guid = $m.Groups[1].Value.ToLower(); name = $m.Groups[3].Value; active = ($m.Groups[1].Value.ToLower() -eq $active) } } })
}
$hib = $false; try { $hib = ((Get-ItemProperty -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Control\Power' -Name HibernateEnabled -ErrorAction Stop).HibernateEnabled -ne 0) } catch {}
$laptop = $false; try { $laptop = [bool](@(Get-CimInstance -ClassName Win32_Battery -ErrorAction Stop).Count) } catch {}
$ram = [uint64]0; try { $ram = [uint64](Get-CimInstance -ClassName Win32_ComputerSystem -ErrorAction Stop).TotalPhysicalMemory } catch {}
ConvertTo-Json -InputObject ([ordered]@{ plans = @($plans); hibernation = $hib; laptop = $laptop; hiberfileBytes = $ram }) -Depth 4 -Compress
"#;

pub fn parse(v: serde_json::Value) -> PowerInfo {
    let mut v = v;
    if let Some(p) = v.get_mut("plans") {
        if p.is_object() {
            *p = serde_json::Value::Array(vec![p.take()]);
        }
    }
    let mut info: PowerInfo = serde_json::from_value(v).unwrap_or_default();
    info.plans.retain(|p| valid_guid(&p.guid));
    info.plans.dedup_by(|a, b| a.guid == b.guid);
    info
}

pub fn valid_guid(g: &str) -> bool {
    let parts: Vec<&str> = g.split('-').collect();
    parts.len() == 5 && parts.iter().zip([8, 4, 4, 4, 12]).all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// PowerShell that makes `base` (High or Ultimate performance) the active plan: the existing
/// plan if Windows shows it, otherwise a copy of it (hidden on Modern Standby PCs and on most
/// installs for Ultimate). A copy made before is reused, so pressing twice doesn't pile them up.
pub fn add_plan_script(base: &str, name_hint: &str) -> String {
    format!(
        r#"$base = '{base}'
$rx = '[0-9a-fA-F]{{8}}(-[0-9a-fA-F]{{4}}){{3}}-[0-9a-fA-F]{{12}}'
$list = powercfg.exe /list | Out-String
if ($list -match $base) {{ powercfg.exe /setactive $base | Out-Null; if ($LASTEXITCODE -eq 0) {{ "active=$base"; exit 0 }} }}
$mine = ''
foreach ($l in ($list -split "`n")) {{ if ($l -match '{name_hint}') {{ $m = [regex]::Match($l, $rx); if ($m.Success) {{ $mine = $m.Value }} }} }}
if (-not $mine) {{ $m = [regex]::Match((powercfg.exe /duplicatescheme $base | Out-String), $rx); if (-not $m.Success) {{ 'unavailable'; exit 2 }}; $mine = $m.Value }}
powercfg.exe /setactive $mine | Out-Null
if ($LASTEXITCODE -ne 0) {{ 'unavailable'; exit 2 }}
"active=$mine""#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guids() {
        assert!(valid_guid(BALANCED) && valid_guid(ULTIMATE));
        assert!(!valid_guid("381b4222-f694-41f0-9685-ff5bb260df2"));
        assert!(!valid_guid("381b4222-f694-41f0-9685-ff5bb260df2e; calc"));
    }

    #[test]
    fn parses_one_or_many_plans() {
        let i = parse(serde_json::json!({"plans":{"guid":BALANCED,"name":"Equilibrado","active":true},"hibernation":true,"laptop":false,"hiberfileBytes":1}));
        assert_eq!(i.plans.len(), 1);
        assert!(i.plans[0].active && i.hibernation);
        let i = parse(serde_json::json!({"plans":[{"guid":"bad","name":"x"},{"guid":HIGH,"name":"Alto rendimiento"}]}));
        assert_eq!(i.plans.len(), 1);
    }

    #[test]
    fn add_plan_script_is_well_formed() {
        let s = add_plan_script(ULTIMATE, "Ultimate|Máximo rendimiento");
        assert!(s.contains("/duplicatescheme $base") && s.contains("{8}") && !s.contains("{{"));
    }
}
