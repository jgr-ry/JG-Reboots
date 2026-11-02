//! Installed desktop programs (the "Apps & features" list): reading them, spotting the
//! preinstalled junk listed in `catalog/bloat.json`, uninstalling them, and which antivirus
//! Windows Security knows about.
//!
//! Programs come from the three Uninstall keys (machine 64-bit, machine 32-bit, user).
//! Uninstalling runs the program's own uninstaller through `Start-Process`, so an uninstaller
//! that needs administrator rights asks for them itself (UAC), and JG Reboots stays a normal
//! user. Success is judged by the program's Uninstall key going away, not by the exit code:
//! many uninstallers hand over to a copy of themselves and return at once.

use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{catalog::Localized, Error, Result};

pub const BLOAT: &str = include_str!("../../../catalog/bloat.json");

// ── What's installed ─────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Program {
    /// `HKLM\<key path>` or `HKCU\<key path>` of its Uninstall entry: unique and stable.
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    /// Bytes (Windows stores KB; 0 when unknown).
    pub size: u64,
    /// `YYYYMMDD` as Windows writes it, or "".
    pub install_date: String,
    /// Installed for every user (HKLM) or only this one (HKCU).
    pub machine: bool,
    /// A Windows Installer (MSI) product.
    pub msi: bool,
    /// The uninstaller has a silent mode (QuietUninstallString or MSI).
    pub silent: bool,
    /// `bloat.json` entry it matches, if any.
    pub bloat: Option<String>,
    /// Antivirus vendor from `bloat.json` it belongs to, if any.
    pub antivirus: Option<String>,
    /// A driver or a utility that controls hardware: never flagged as junk.
    pub hardware: bool,
    #[serde(skip)]
    pub uninstall: String,
    #[serde(skip)]
    pub quiet: Option<String>,
    #[serde(skip)]
    pub key_name: String,
}

/// PowerShell that prints every Uninstall entry as JSON.
pub const LIST_SCRIPT: &str = r#"
$keys = @(
  @{ Path = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'; Hive = 'HKLM'; Key = 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall' },
  @{ Path = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'; Hive = 'HKLM'; Key = 'SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall' },
  @{ Path = 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'; Hive = 'HKCU'; Key = 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall' }
)
$out = foreach ($k in $keys) {
  Get-ItemProperty -Path $k.Path -ErrorAction SilentlyContinue | ForEach-Object {
    [pscustomobject]@{
      hive = $k.Hive; key = $k.Key; name = $_.PSChildName
      displayName = $_.DisplayName; publisher = $_.Publisher; version = $_.DisplayVersion
      size = $_.EstimatedSize; installDate = $_.InstallDate
      uninstall = $_.UninstallString; quiet = $_.QuietUninstallString
      systemComponent = $_.SystemComponent; parent = $_.ParentKeyName; releaseType = $_.ReleaseType
      msi = $_.WindowsInstaller; noRemove = $_.NoRemove
    }
  }
}
ConvertTo-Json -InputObject @($out) -Compress -Depth 2
"#;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEntry {
    hive: String,
    key: String,
    name: String,
    display_name: Option<serde_json::Value>,
    publisher: Option<serde_json::Value>,
    version: Option<serde_json::Value>,
    size: Option<serde_json::Value>,
    install_date: Option<serde_json::Value>,
    uninstall: Option<serde_json::Value>,
    quiet: Option<serde_json::Value>,
    system_component: Option<serde_json::Value>,
    parent: Option<serde_json::Value>,
    release_type: Option<serde_json::Value>,
    msi: Option<serde_json::Value>,
    no_remove: Option<serde_json::Value>,
}

fn text(v: &Option<serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => s.trim().to_string(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn number(v: &Option<serde_json::Value>) -> u64 {
    match v {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(serde_json::Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// The programs the user would see in Settings › Apps: with a name and an uninstaller, and
/// without system components, updates and patches. One per name and hive (the same product
/// sometimes registers twice).
pub fn parse(json: &serde_json::Value, bloat: &BloatCatalog) -> Vec<Program> {
    let raw: Vec<RawEntry> = match json {
        serde_json::Value::Array(_) => serde_json::from_value(json.clone()).unwrap_or_default(),
        serde_json::Value::Object(_) => serde_json::from_value(json.clone()).map(|e| vec![e]).unwrap_or_default(),
        _ => Vec::new(),
    };
    let mut out: Vec<Program> = Vec::new();
    for e in raw {
        let name = text(&e.display_name);
        let uninstall = text(&e.uninstall);
        if name.is_empty() || uninstall.is_empty() || number(&e.system_component) == 1 || number(&e.no_remove) == 1 {
            continue;
        }
        if !text(&e.parent).is_empty() {
            continue;
        }
        let rt = text(&e.release_type).to_ascii_lowercase();
        if rt.contains("update") || rt.contains("hotfix") || rt.contains("service pack") {
            continue;
        }
        let machine = e.hive == "HKLM";
        let msi = number(&e.msi) == 1 || uninstall.to_ascii_lowercase().starts_with("msiexec");
        let quiet = Some(text(&e.quiet)).filter(|q| !q.is_empty());
        let id = format!("{}\\{}\\{}", e.hive, e.key, e.name);
        if out.iter().any(|p| p.id.eq_ignore_ascii_case(&id)) {
            continue;
        }
        let publisher = text(&e.publisher);
        let mut p = Program {
            id,
            name,
            publisher,
            version: text(&e.version),
            size: number(&e.size).saturating_mul(1024),
            install_date: text(&e.install_date),
            machine,
            msi: msi && msi_product_code(&e.name, &uninstall).is_some(),
            silent: quiet.is_some() || (msi && msi_product_code(&e.name, &uninstall).is_some()),
            bloat: None,
            antivirus: None,
            hardware: false,
            uninstall,
            quiet,
            key_name: e.name,
        };
        p.hardware = bloat.is_protected(&p.name);
        p.bloat = bloat.match_program(&p.name, &p.publisher).map(|b| b.id.clone());
        p.antivirus = bloat.antivirus_for(&p.name).map(|a| a.vendor.clone());
        out.push(p);
    }
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

/// Lists the installed programs (Windows only; empty elsewhere).
pub fn list(bloat: &BloatCatalog) -> Result<Vec<Program>> {
    if !cfg!(windows) {
        return Ok(Vec::new());
    }
    let v = crate::proc::powershell_json(LIST_SCRIPT, Duration::from_secs(60)).map_err(Error::Other)?;
    Ok(parse(&v, bloat))
}

// ── How to uninstall one ───────────────────────────────────────────────────

/// `{GUID}` of an MSI product, from its key name or its uninstall command.
/// The command's own GUID wins when it is an msiexec command (the key name can differ).
pub fn msi_product_code(key_name: &str, uninstall: &str) -> Option<String> {
    let re = Regex::new(r"(?i)\{[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\}").unwrap();
    let from_cmd = uninstall.trim_start_matches('"').to_ascii_lowercase().starts_with("msiexec").then(|| re.find(uninstall)).flatten();
    from_cmd.or_else(|| re.find(key_name)).or_else(|| re.find(uninstall)).map(|m| m.as_str().to_uppercase())
}

/// Splits a Windows command line into the program and the rest of the arguments, the way
/// Uninstall entries are written: quoted (`"C:\x\unins000.exe" /x`) or not
/// (`C:\Program Files\x\uninstall.exe /S`, spaces and all).
pub fn split_command(cmd: &str) -> (String, String) {
    let cmd = cmd.trim();
    if let Some(rest) = cmd.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return (rest[..end].to_string(), rest[end + 1..].trim().to_string());
        }
        return (rest.to_string(), String::new());
    }
    let lower = cmd.to_ascii_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".com"] {
        let mut from = 0;
        while let Some(i) = lower[from..].find(ext) {
            let end = from + i + ext.len();
            if end == cmd.len() || cmd.as_bytes()[end] == b' ' {
                return (cmd[..end].to_string(), cmd[end..].trim().to_string());
            }
            from = end;
        }
    }
    match cmd.split_once(' ') {
        Some((p, a)) => (p.to_string(), a.trim().to_string()),
        None => (cmd.to_string(), String::new()),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub program: String,
    pub args: String,
    /// Runs without asking anything (beyond UAC).
    pub silent: bool,
}

/// What to run: MSI products through `msiexec /x` with a progress bar (so Windows Installer
/// can ask for administrator rights), the program's silent uninstaller when it has one, and
/// otherwise its normal uninstaller, which the user clicks through.
pub fn plan(p: &Program) -> Plan {
    if p.msi {
        if let Some(code) = msi_product_code(&p.key_name, &p.uninstall) {
            return Plan { program: "msiexec.exe".into(), args: format!("/x {code} /passive /norestart"), silent: true };
        }
    }
    if let Some(q) = &p.quiet {
        let (program, args) = split_command(q);
        return Plan { program, args, silent: true };
    }
    let (program, args) = split_command(&p.uninstall);
    Plan { program, args, silent: false }
}

/// A PowerShell single-quoted string. PowerShell also takes the typographic quotes
/// (U+2018…U+201B) as single quotes, so every one of them is doubled.
pub fn ps_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// PowerShell that runs a plan and exits with the uninstaller's exit code (1223 when the
/// user says no to UAC). ShellExecute, so an uninstaller that needs administrator rights asks
/// for them; and it waits for that process only (Start-Process -Wait would also wait for a
/// browser or an Explorer it happens to start).
pub fn run_script(plan: &Plan) -> String {
    format!(
        "try {{ $psi = New-Object System.Diagnostics.ProcessStartInfo({}, {}); $psi.UseShellExecute = $true; \
         $p = [System.Diagnostics.Process]::Start($psi); $p.WaitForExit(); exit $p.ExitCode }} \
         catch {{ $e = $_.Exception; while ($e.InnerException) {{ $e = $e.InnerException }}; \
         if ($e.NativeErrorCode -eq 1223) {{ exit 1223 }}; Write-Output $e.Message; exit 1 }}",
        ps_quote(&plan.program),
        ps_quote(&plan.args)
    )
}

/// Hive and key path of a program id (`HKLM\SOFTWARE\...`).
pub fn key_of(id: &str) -> Option<(crate::registry::Hive, &str)> {
    let (h, k) = id.split_once('\\')?;
    let hive = match h {
        "HKLM" => crate::registry::Hive::LocalMachine,
        "HKCU" => crate::registry::Hive::CurrentUser,
        _ => return None,
    };
    k.to_ascii_lowercase().contains("\\uninstall\\").then_some((hive, k))
}

// ── The junk list ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BloatEntry {
    pub id: String,
    pub label: Localized,
    /// Case-insensitive regex on the program's DisplayName.
    pub name_pattern: String,
    /// Optional case-insensitive regex on the Publisher.
    #[serde(default)]
    pub publisher_pattern: Option<String>,
    /// antivirus | trial | oem | games | promo | microsoft
    pub category: String,
    /// Pure junk: selected by "recommended cleanup".
    #[serde(default)]
    pub recommended: bool,
    /// A special removal routine instead of the generic uninstaller ("onedrive").
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub note: Option<Localized>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AntivirusVendor {
    pub vendor: String,
    /// Case-insensitive regexes on product / program names.
    pub name_patterns: Vec<String>,
    #[serde(default)]
    pub removal_tool: Option<String>,
    #[serde(default)]
    pub removal_tool_url: Option<String>,
    #[serde(default)]
    pub note: Option<Localized>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BloatCatalog {
    pub format: String,
    pub version: u32,
    /// Drivers and hardware utilities (regexes on the name): never flagged.
    #[serde(default)]
    pub protect: Vec<String>,
    pub antivirus: Vec<AntivirusVendor>,
    pub programs: Vec<BloatEntry>,
    #[serde(skip)]
    compiled: Vec<(Regex, Option<Regex>)>,
    #[serde(skip)]
    av_compiled: Vec<Vec<Regex>>,
    #[serde(skip)]
    protect_compiled: Vec<Regex>,
}

fn ci(p: &str) -> std::result::Result<Regex, regex::Error> {
    Regex::new(&format!("(?i){p}"))
}

impl BloatCatalog {
    pub fn parse(json: &str) -> Result<Self> {
        let mut c: BloatCatalog = serde_json::from_str(json).map_err(|e| Error::Catalog(e.to_string()))?;
        if c.format != "jgr-bloat" {
            return Err(Error::Catalog("not a bloat list".into()));
        }
        let mut ids = std::collections::HashSet::new();
        for b in &c.programs {
            if !ids.insert(b.id.clone()) {
                return Err(Error::Catalog(format!("duplicate bloat id {}", b.id)));
            }
            let n = ci(&b.name_pattern).map_err(|e| Error::Catalog(format!("{}: {e}", b.id)))?;
            let p = b.publisher_pattern.as_deref().map(ci).transpose().map_err(|e| Error::Catalog(format!("{}: {e}", b.id)))?;
            c.compiled.push((n, p));
        }
        for a in &c.antivirus {
            if let Some(u) = &a.removal_tool_url {
                if !u.starts_with("https://") {
                    return Err(Error::Catalog(format!("{}: removal tool must be https", a.vendor)));
                }
            }
            let v = a.name_patterns.iter().map(|p| ci(p)).collect::<std::result::Result<Vec<_>, _>>().map_err(|e| Error::Catalog(format!("{}: {e}", a.vendor)))?;
            c.av_compiled.push(v);
        }
        c.protect_compiled = c.protect.iter().map(|p| ci(p)).collect::<std::result::Result<Vec<_>, _>>().map_err(|e| Error::Catalog(format!("protect: {e}")))?;
        Ok(c)
    }

    pub fn bundled() -> Result<Self> {
        Self::parse(BLOAT)
    }

    pub fn entry(&self, id: &str) -> Option<&BloatEntry> {
        self.programs.iter().find(|b| b.id == id)
    }

    pub fn is_protected(&self, name: &str) -> bool {
        self.protect_compiled.iter().any(|r| r.is_match(name))
    }

    pub fn match_program(&self, name: &str, publisher: &str) -> Option<&BloatEntry> {
        if self.is_protected(name) {
            return None;
        }
        self.programs.iter().zip(&self.compiled).find(|(_, (n, p))| n.is_match(name) && p.as_ref().is_none_or(|p| p.is_match(publisher))).map(|(b, _)| b)
    }

    pub fn antivirus_for(&self, name: &str) -> Option<&AntivirusVendor> {
        self.antivirus.iter().zip(&self.av_compiled).find(|(_, res)| res.iter().any(|r| r.is_match(name))).map(|(a, _)| a)
    }
}

/// Which alternative of a `a|b|c` pattern a name matches (0 for the first): products whose
/// pieces must go in order list them in that order (HP Wolf Security before its service).
pub fn pattern_rank(pattern: &str, name: &str) -> usize {
    let mut parts = Vec::new();
    let (mut depth, mut start, mut esc) = (0i32, 0usize, false);
    for (i, c) in pattern.char_indices() {
        match c {
            _ if esc => esc = false,
            '\\' => esc = true,
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '|' if depth == 0 => {
                parts.push(&pattern[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&pattern[start..]);
    parts.iter().position(|p| ci(p).is_ok_and(|r| r.is_match(name))).unwrap_or(parts.len())
}

// ── Antivirus ──────────────────────────────────────────────────────────────

/// One antivirus as Windows Security (Security Center) reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AntivirusProduct {
    pub name: String,
    /// Real-time protection on.
    pub enabled: bool,
    /// Signatures up to date.
    pub up_to_date: bool,
    pub defender: bool,
    /// Vendor entry in bloat.json (removal tool, notes).
    pub vendor: Option<String>,
    /// Matching installed programs (their ids), to uninstall.
    pub programs: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefenderStatus {
    /// "Normal", "Passive", "EDR Block Mode", "SxS Passive"… ("" when unknown).
    pub mode: String,
    pub real_time: bool,
    pub tamper_protected: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityInfo {
    pub products: Vec<AntivirusProduct>,
    pub defender: Option<DefenderStatus>,
}

pub const SECURITY_SCRIPT: &str = r#"
$av = @(Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct -ErrorAction SilentlyContinue | ForEach-Object {
  [pscustomobject]@{ name = $_.displayName; state = [int64]$_.productState; exe = $_.pathToSignedProductExe }
})
$mp = $null
try { $s = Get-MpComputerStatus -ErrorAction Stop; $mp = [pscustomobject]@{ mode = [string]$s.AMRunningMode; realTime = [bool]$s.RealTimeProtectionEnabled; tamper = [bool]$s.IsTamperProtected } } catch {}
ConvertTo-Json -InputObject ([pscustomobject]@{ av = $av; defender = $mp }) -Compress -Depth 3
"#;

/// Security Center's `productState` (undocumented; the community decoding): `0xF000` is
/// the scanner state (`0x1000` = on), `0x00F0` the signatures (0 = up to date).
pub fn decode_state(state: i64) -> (bool, bool) {
    (state & 0xF000 == 0x1000, state & 0x00F0 == 0)
}

pub fn parse_security(json: &serde_json::Value, programs: &[Program], bloat: &BloatCatalog) -> SecurityInfo {
    let mut info = SecurityInfo::default();
    let list = match json.get("av") {
        Some(serde_json::Value::Array(a)) => a.clone(),
        Some(o @ serde_json::Value::Object(_)) => vec![o.clone()],
        _ => Vec::new(),
    };
    for a in list {
        let name = a.get("name").and_then(|v| v.as_str()).unwrap_or_default().trim().to_string();
        if name.is_empty() || info.products.iter().any(|p| p.name == name) {
            continue;
        }
        let (enabled, up_to_date) = decode_state(a.get("state").and_then(|v| v.as_i64()).unwrap_or(0));
        let exe = a.get("exe").and_then(|v| v.as_str()).unwrap_or_default().to_ascii_lowercase();
        let defender = name.to_ascii_lowercase().contains("defender") || exe.contains("windowsdefender://");
        let vendor = bloat.antivirus_for(&name).map(|v| v.vendor.clone());
        let programs = match &vendor {
            Some(v) if !defender => programs.iter().filter(|p| p.antivirus.as_deref() == Some(v.as_str())).map(|p| p.id.clone()).collect(),
            _ => Vec::new(),
        };
        info.products.push(AntivirusProduct { name, enabled, up_to_date, defender, vendor, programs });
    }
    // Antivirus programs installed but not registered with Security Center (expired trials).
    for p in programs.iter().filter(|p| p.antivirus.is_some()) {
        let v = p.antivirus.clone();
        match info.products.iter_mut().find(|x| !x.defender && x.vendor == v) {
            Some(x) if !x.programs.contains(&p.id) => x.programs.push(p.id.clone()),
            Some(_) => {}
            None => info.products.push(AntivirusProduct { name: p.name.clone(), enabled: false, up_to_date: false, defender: false, vendor: v, programs: vec![p.id.clone()] }),
        }
    }
    if let Some(d) = json.get("defender").filter(|d| d.is_object()) {
        info.defender = Some(DefenderStatus {
            mode: d.get("mode").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
            real_time: d.get("realTime").and_then(|v| v.as_bool()).unwrap_or(false),
            tamper_protected: d.get("tamper").and_then(|v| v.as_bool()).unwrap_or(false),
        });
    }
    info
}

pub fn security(programs: &[Program], bloat: &BloatCatalog) -> SecurityInfo {
    if !cfg!(windows) {
        return SecurityInfo::default();
    }
    match crate::proc::powershell_json(SECURITY_SCRIPT, Duration::from_secs(60)) {
        Ok(v) => parse_security(&v, programs, bloat),
        Err(_) => SecurityInfo::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat() -> BloatCatalog {
        BloatCatalog::parse(
            r#"{"format":"jgr-bloat","version":1,
            "antivirus":[{"vendor":"McAfee","namePatterns":["^McAfee"],"removalTool":"MCPR","removalToolUrl":"https://example.com/mcpr"}],
            "programs":[{"id":"wildtangent","label":{"es":"WildTangent","en":"WildTangent"},"namePattern":"wildtangent","category":"games","recommended":true},
                        {"id":"mcafee","label":{"es":"McAfee","en":"McAfee"},"namePattern":"^mcafee","category":"antivirus","recommended":true}]}"#,
        )
        .unwrap()
    }

    #[test]
    fn bundled_bloat_list_is_valid() {
        let b = BloatCatalog::bundled().unwrap();
        assert!(!b.programs.is_empty());
        assert!(!b.antivirus.is_empty());
        // Never flag Windows itself or drivers as junk.
        for name in [
            "Microsoft Edge",
            "Realtek High Definition Audio Driver",
            "NVIDIA Graphics Driver 566.36",
            "Microsoft Visual C++ 2015-2022 Redistributable (x64)",
            "Intel(R) Chipset Device Software",
            "Synaptics Pointing Device Driver",
        ] {
            assert!(b.match_program(name, "").is_none(), "{name} must not be flagged");
        }
        assert!(b.antivirus_for("Microsoft Defender Antivirus").is_none());
        assert_eq!(b.match_program("McAfee LiveSafe", "McAfee, LLC").map(|e| e.id.as_str()), Some("mcafee-suite"));
        assert_eq!(b.match_program("WildTangent Games", "WildTangent").map(|e| e.id.as_str()), Some("wildtangent"));
        assert!(b.match_program("Dropbox", "Dropbox, Inc.").is_none(), "the real Dropbox client is not junk");
        assert_eq!(b.antivirus_for("Norton 360").map(|a| a.vendor.as_str()), Some("Norton"));
        assert!(b.is_protected("Realtek High Definition Audio Driver"));
    }

    #[test]
    fn splits_command_lines() {
        assert_eq!(split_command(r#""C:\Program Files\App\unins000.exe" /SILENT"#), (r"C:\Program Files\App\unins000.exe".into(), "/SILENT".into()));
        assert_eq!(split_command(r"C:\Program Files\App X\uninstall.exe /S"), (r"C:\Program Files\App X\uninstall.exe".into(), "/S".into()));
        assert_eq!(split_command(r"C:\Program Files\App\uninst.exe"), (r"C:\Program Files\App\uninst.exe".into(), String::new()));
        assert_eq!(split_command(r"MsiExec.exe /I{11111111-2222-3333-4444-555555555555}"), ("MsiExec.exe".into(), "/I{11111111-2222-3333-4444-555555555555}".into()));
        assert_eq!(split_command(r"C:\exe dir\a.exe.bak\u.exe --x"), (r"C:\exe dir\a.exe.bak\u.exe".into(), "--x".into()));
    }

    #[test]
    fn reads_programs_and_skips_system_parts() {
        let json = serde_json::json!([
            {"hive":"HKLM","key":"SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall","name":"{11111111-2222-3333-4444-555555555555}",
             "displayName":"McAfee LiveSafe","publisher":"McAfee, LLC","version":"16.0","size":204800,"uninstall":"MsiExec.exe /I{11111111-2222-3333-4444-555555555555}","msi":1},
            {"hive":"HKLM","key":"SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall","name":"WT","displayName":"WildTangent Games","uninstall":"\"C:\\WT\\uninstall.exe\"","quiet":"\"C:\\WT\\uninstall.exe\" /S"},
            {"hive":"HKCU","key":"SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall","name":"OneDriveSetup.exe","displayName":"Microsoft OneDrive","uninstall":"C:\\Users\\x\\AppData\\Local\\Microsoft\\OneDrive\\25.1\\OneDriveSetup.exe /uninstall"},
            {"hive":"HKLM","key":"k","name":"a","displayName":"Some Runtime","uninstall":"x.exe","systemComponent":1},
            {"hive":"HKLM","key":"k","name":"b","displayName":"Update for X","uninstall":"x.exe","parent":"X"},
            {"hive":"HKLM","key":"k","name":"c","displayName":"KB123","uninstall":"x.exe","releaseType":"Security Update"},
            {"hive":"HKLM","key":"k","name":"d","displayName":"No uninstaller"},
            {"hive":"HKLM","key":"k2","name":"e","displayName":"WildTangent Games","uninstall":"y.exe"}
        ]);
        let ps = parse(&json, &cat());
        let names: Vec<_> = ps.iter().map(|p| p.name.as_str()).collect();
        // Both registrations of the same program are kept: removing one would leave the other.
        assert_eq!(names, ["McAfee LiveSafe", "Microsoft OneDrive", "WildTangent Games", "WildTangent Games"]);
        let mc = &ps[0];
        assert!(mc.machine && mc.msi && mc.silent);
        assert_eq!(mc.size, 204800 * 1024);
        assert_eq!(mc.bloat.as_deref(), Some("mcafee"));
        assert_eq!(mc.antivirus.as_deref(), Some("McAfee"));
        assert_eq!(plan(mc), Plan { program: "msiexec.exe".into(), args: "/x {11111111-2222-3333-4444-555555555555} /passive /norestart".into(), silent: true });
        let od = &ps[1];
        assert!(!od.machine && !od.silent && od.bloat.is_none());
        assert_eq!(plan(od).args, "/uninstall");
        let wt = &ps[2];
        assert_eq!(plan(wt), Plan { program: r"C:\WT\uninstall.exe".into(), args: "/S".into(), silent: true });
        assert_eq!(key_of(&wt.id).unwrap().1, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\WT");
        assert!(key_of("HKLM\\SOFTWARE\\Evil").is_none());
    }

    #[test]
    fn run_script_quotes_paths() {
        let s = run_script(&Plan { program: r"C:\Bob's Apps\u.exe".into(), args: "/S".into(), silent: true });
        assert!(s.contains(r"ProcessStartInfo('C:\Bob''s Apps\u.exe', '/S')"));
        assert!(s.contains("UseShellExecute = $true") && s.contains("WaitForExit()"));
        // PowerShell treats typographic quotes as quotes too: they are doubled, not closing.
        assert_eq!(ps_quote("Baldur\u{2019}s Gate"), "'Baldur\u{2019}\u{2019}s Gate'");
        assert_eq!(ps_quote("x\u{2018}); evil; (\u{2019}"), "'x\u{2018}\u{2018}); evil; (\u{2019}\u{2019}'");
    }

    #[test]
    fn ranks_by_pattern_order() {
        let p = r"^HP Wolf Security( - Console)?$|^HP Security Update Service$|^HP Sure (Click|Sense)";
        assert_eq!(pattern_rank(p, "HP Wolf Security - Console"), 0);
        assert_eq!(pattern_rank(p, "HP Security Update Service"), 1);
        assert_eq!(pattern_rank(p, "HP Sure Click"), 2);
    }

    #[test]
    fn msi_code_comes_from_the_command_first() {
        let k = "{AAAAAAAA-0000-0000-0000-000000000000}";
        assert_eq!(msi_product_code(k, "MsiExec.exe /X{BBBBBBBB-0000-0000-0000-000000000000}").unwrap(), "{BBBBBBBB-0000-0000-0000-000000000000}");
        assert_eq!(msi_product_code(k, r#""C:\x\setup.exe" /uninstall"#).unwrap(), k);
    }

    #[test]
    fn decodes_security_center() {
        // Defender on and current; an expired McAfee off and out of date.
        assert_eq!(decode_state(397568), (true, true));
        assert_eq!(decode_state(393472), (false, true));
        assert_eq!(decode_state(262160), (false, false));
        let json = serde_json::json!({"av":[{"name":"Windows Defender","state":393472,"exe":"windowsdefender://"},{"name":"McAfee LiveSafe","state":266256,"exe":"C:\\x.exe"}],
            "defender":{"mode":"Passive","realTime":false,"tamper":true}});
        let progs = parse(
            &serde_json::json!([{"hive":"HKLM","key":"SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall","name":"m","displayName":"McAfee LiveSafe","uninstall":"m.exe"}]),
            &cat(),
        );
        let s = parse_security(&json, &progs, &cat());
        assert_eq!(s.products.len(), 2);
        assert!(s.products[0].defender && s.products[0].programs.is_empty());
        assert_eq!(s.products[1].programs, vec![progs[0].id.clone()]);
        assert_eq!(s.defender.unwrap().mode, "Passive");
    }
}
