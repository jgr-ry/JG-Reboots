//! Windows tweaks: documented registry settings that can always be undone.
//!
//! Before a tweak changes a value, the value that was there (or "absent") is saved in
//! `tweaks-state.json`, so undoing restores what this PC had, not an assumed default.
//! Per-user values are written by JG Reboots itself; machine-wide values (HKLM) go through
//! one elevated job, with a restore point first.

use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    catalog::Localized,
    elevated::Op,
    registry::{Hive, RegValue, Registry},
    Error, Result,
};

pub const BUNDLED: &str = include_str!("../../../catalog/tweaks.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TweakCatalog {
    pub format: String,
    pub version: u32,
    pub groups: Vec<TweakGroup>,
    pub tweaks: Vec<Tweak>,
    /// Preinstalled Store apps that can be removed.
    pub appx: Vec<AppxApp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TweakGroup {
    pub id: String,
    pub icon: String,
    pub name: Localized,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Restart {
    None,
    Explorer,
    SignOut,
    Reboot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tweak {
    pub id: String,
    pub group: String,
    pub name: Localized,
    pub description: Localized,
    pub restart: Restart,
    /// Lowest Windows build where it works (22000 = Windows 11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_build: Option<u32>,
    /// Highest Windows build where it still does something (older Copilot, say).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_build: Option<u32>,
    /// A key (HKLM) that must already exist: services that may not be on this PC. Writing
    /// to a missing service would only leave a junk key behind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires_key: Option<String>,
    /// Part of the one-click "recommended cleanup" (ads, AI, telemetry extras).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recommended: bool,
    #[serde(default)]
    pub values: Vec<TweakValue>,
    /// Scheduled tasks turned off when the tweak is on (telemetry tasks), full paths.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TweakValue {
    pub hive: Hive,
    pub key: String,
    /// Value name; "" is the key's default value.
    pub name: String,
    pub on: RegValue,
    /// Windows' own value when the tweak is off; None means the value is absent.
    #[serde(default)]
    pub default: Option<RegValue>,
    /// Undo deletes this whole key instead of a value (e.g. the classic menu CLSID).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_key_on_undo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppxApp {
    /// Package name for Get-AppxPackage.
    pub name: String,
    pub label: Localized,
    /// Microsoft Store product id, to put it back.
    #[serde(default)]
    pub store_id: Option<String>,
    /// Not suggested by default (Xbox apps: some people use them).
    #[serde(default)]
    pub opt_in: bool,
    /// promo | microsoft | xbox | communication | ai | media
    #[serde(default = "default_appx_category")]
    pub category: String,
    /// Part of the one-click "recommended cleanup".
    #[serde(default)]
    pub recommended: bool,
    /// A caveat to show next to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Localized>,
}

fn default_appx_category() -> String {
    "microsoft".into()
}

/// Whether the tweak means anything on this PC (its required key is there).
pub fn available(tw: &Tweak, reg: &dyn Registry) -> bool {
    tw.requires_key.as_deref().is_none_or(|k| reg.key_exists(Hive::LocalMachine, k))
}

/// Values that only an administrator can write: HKLM, and policies even under HKCU
/// (`HKCU\Software\Policies` is read-only for standard users).
pub fn needs_admin(hive: Hive, key: &str) -> bool {
    hive == Hive::LocalMachine || key.to_ascii_lowercase().starts_with("software\\policies")
}

impl Tweak {
    pub fn admin(&self) -> bool {
        !self.tasks.is_empty() || self.values.iter().any(|v| needs_admin(v.hive, &v.key))
    }
}

impl TweakCatalog {
    pub fn bundled() -> Result<Self> {
        let c: TweakCatalog = serde_json::from_str(BUNDLED).map_err(|e| Error::Catalog(format!("tweaks: {e}")))?;
        c.validate()?;
        Ok(c)
    }

    pub fn tweak(&self, id: &str) -> Option<&Tweak> {
        self.tweaks.iter().find(|t| t.id == id)
    }

    pub fn validate(&self) -> Result<()> {
        let mut errs = Vec::new();
        let groups: Vec<&str> = self.groups.iter().map(|g| g.id.as_str()).collect();
        let mut ids = std::collections::HashSet::new();
        for t in &self.tweaks {
            if !ids.insert(t.id.as_str()) {
                errs.push(format!("duplicate tweak {}", t.id));
            }
            if !groups.contains(&t.group.as_str()) {
                errs.push(format!("tweak {}: unknown group {}", t.id, t.group));
            }
            if t.values.is_empty() && t.tasks.is_empty() {
                errs.push(format!("tweak {} changes nothing", t.id));
            }
            for task in &t.tasks {
                if !crate::elevated::safe_task_path(task) {
                    errs.push(format!("tweak {}: bad task path {task}", t.id));
                }
            }
            for l in [&t.name, &t.description] {
                if l.get("es").is_none() || l.get("en").is_none() {
                    errs.push(format!("tweak {}: es/en text missing", t.id));
                }
            }
            for v in &t.values {
                if v.key.starts_with('\\') || v.key.contains("HKEY") || v.key.contains('/') {
                    errs.push(format!("tweak {}: key must be relative to its hive: {}", t.id, v.key));
                }
                if Some(&v.on) == v.default.as_ref() {
                    errs.push(format!("tweak {}: {} on equals default", t.id, v.name));
                }
            }
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(Error::Catalog(errs.join("; ")))
        }
    }
}

/// Values saved before the first change, so undo restores them. Key: "HKCU\key\name".
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct TweakState {
    #[serde(default)]
    pub saved: BTreeMap<String, Option<RegValue>>,
}

fn slot(v: &TweakValue) -> String {
    format!("{}\\{}\\{}", if v.hive == Hive::CurrentUser { "HKCU" } else { "HKLM" }, v.key.to_ascii_lowercase(), v.name.to_ascii_lowercase())
}

impl TweakState {
    /// The tweak was turned off for good: its saved values are no longer needed. Only after
    /// the undo ran, or a declined administrator prompt would lose what this PC had.
    pub fn forget(&mut self, t: &Tweak) {
        for v in &t.values {
            self.saved.remove(&slot(v));
        }
    }
}

pub struct TweakStore {
    path: PathBuf,
    pub state: TweakState,
}

impl TweakStore {
    pub fn open(path: PathBuf) -> Self {
        let state = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        TweakStore { path, state }
    }
    pub fn save(&self) -> Result<()> {
        let json = serde_json::to_vec_pretty(&self.state).map_err(|e| Error::Other(e.to_string()))?;
        crate::fsutil::write_atomic(&self.path, &json)?;
        Ok(())
    }
}

/// Whether a tweak is fully on in this registry.
pub fn is_on(t: &Tweak, reg: &dyn Registry) -> bool {
    t.values.iter().all(|v| reg.get(v.hive, &v.key, &v.name).as_ref() == Some(&v.on))
}

/// The registry operations that turn `t` on or off. Turning on records the current values
/// in `state` (only the first time, so repeated applies keep the original; and not when the
/// tweak was already on, or undoing it would turn it "off" into on). Turning off leaves them
/// there: [`TweakState::forget`] them once it is done.
pub fn plan(t: &Tweak, enable: bool, reg: &dyn Registry, state: &mut TweakState) -> Vec<Op> {
    let mut ops = Vec::new();
    if !available(t, reg) {
        return ops;
    }
    let already_on = is_on(t, reg);
    for v in &t.values {
        let k = slot(v);
        if enable {
            if !already_on {
                state.saved.entry(k).or_insert_with(|| reg.get(v.hive, &v.key, &v.name));
            }
            ops.push(Op::RegSet { hive: v.hive, key: v.key.clone(), name: v.name.clone(), value: v.on.clone() });
        } else {
            let before = state.saved.get(&k).cloned().unwrap_or_else(|| v.default.clone());
            match (before, &v.delete_key_on_undo) {
                (_, Some(key)) => ops.push(Op::RegDelete { hive: v.hive, key: key.clone(), name: None }),
                (Some(val), None) => ops.push(Op::RegSet { hive: v.hive, key: v.key.clone(), name: v.name.clone(), value: val }),
                (None, None) => ops.push(Op::RegDelete { hive: v.hive, key: v.key.clone(), name: Some(v.name.clone()) }),
            }
        }
    }
    // Telemetry tasks: off while the tweak is on, back on when undone.
    for task in &t.tasks {
        ops.push(Op::ScheduledTask { path: task.clone(), enable: !enable });
    }
    ops
}

/// Splits ops into the ones this process can do and the ones that need administrator rights.
pub fn split_by_hive(ops: Vec<Op>) -> (Vec<Op>, Vec<Op>) {
    ops.into_iter().partition(|op| match op {
        Op::RegSet { hive, key, .. } | Op::RegDelete { hive, key, .. } => !needs_admin(*hive, key),
        _ => false,
    })
}

/// PowerShell that lists which of `names` are installed for this user, as a JSON array.
pub fn appx_list_script(names: &[String]) -> String {
    let list = names.iter().map(|n| format!("'{}'", safe_package_name(n))).collect::<Vec<_>>().join(",");
    format!("@(@({list}) | Where-Object {{ Get-AppxPackage -Name $_ }}) | ConvertTo-Json -Compress")
}

/// PowerShell that removes one Store app for this user.
pub fn appx_remove_script(name: &str) -> String {
    format!("Get-AppxPackage -Name '{}' | Remove-AppxPackage", safe_package_name(name))
}

/// A package name with nothing but what package names are made of.
pub fn safe_package_name(name: &str) -> String {
    name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')).collect()
}

/// The C# that lets PowerShell push a setting into the running session, so an appearance
/// tweak shows up now instead of after the next sign-out.
const SPI_SRC: &str = r#"
using System;
using System.Runtime.InteropServices;
public static class JgSpi {
  [DllImport("user32.dll", SetLastError=true)] static extern bool SystemParametersInfo(uint a, uint u, IntPtr p, uint f);
  [DllImport("user32.dll", SetLastError=true)] static extern bool SystemParametersInfo(uint a, uint u, ref int p, uint f);
  [DllImport("user32.dll", SetLastError=true, CharSet=CharSet.Auto)] static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, string l, uint fl, uint to, out IntPtr r);
  const uint SEND = 0x2; // SPIF_SENDWININICHANGE (registry is already written)
  [StructLayout(LayoutKind.Sequential)] struct ANIMATIONINFO { public uint cbSize; public int iMinAnimate; }
  public static void Animation(int on){ var a=new ANIMATIONINFO(); a.cbSize=(uint)Marshal.SizeOf(a); a.iMinAnimate=on; IntPtr p=Marshal.AllocHGlobal((int)a.cbSize); try{ Marshal.StructureToPtr(a,p,false); SystemParametersInfo(0x0049,a.cbSize,p,SEND);}finally{Marshal.FreeHGlobal(p);} }
  public static void UiEffects(int on){ SystemParametersInfo(0x103F,0,(IntPtr)on,SEND); }
  public static void MenuDelay(uint ms){ SystemParametersInfo(0x006B,ms,IntPtr.Zero,SEND); }
  public static void KeyDelay(uint v){ SystemParametersInfo(0x0017,v,IntPtr.Zero,SEND); }
  public static void KeySpeed(uint v){ SystemParametersInfo(0x000B,v,IntPtr.Zero,SEND); }
  public static void Mouse(int s,int t1,int t2){ int[] m=new int[]{t1,t2,s}; GCHandle h=GCHandle.Alloc(m,GCHandleType.Pinned); try{ SystemParametersInfo(0x0004,0,h.AddrOfPinnedObject(),SEND);}finally{h.Free();} }
  public static void Colors(){ IntPtr r; SendMessageTimeout((IntPtr)0xffff,0x1A,IntPtr.Zero,"ImmersiveColorSet",0x2,200,out r); }
}
"#;

/// PowerShell that makes the just-changed appearance tweaks take effect in this session
/// (otherwise they only show after a sign-out). Reads the values it needs from the registry,
/// so it works for turning a tweak on and off. Runs unelevated (SystemParametersInfo is
/// per-session). Returns None when none of the ids benefit from it.
pub fn live_refresh_script(ids: &[&str]) -> Option<String> {
    const LIVE: &[&str] = &["fewer-animations", "faster-menus", "fast-key-repeat", "no-mouse-acceleration", "no-transparency", "dark-mode"];
    if !ids.iter().any(|id| LIVE.contains(id)) {
        return None;
    }
    let mut body = String::new();
    let get = |key: &str, name: &str, default: i64| {
        format!("$(try {{ [int](Get-ItemProperty -LiteralPath 'HKCU:\\{key}' -Name '{name}' -ErrorAction Stop).'{name}' }} catch {{ {default} }})")
    };
    if ids.contains(&"fewer-animations") {
        body.push_str(&format!(
            "[JgSpi]::Animation({}); [JgSpi]::UiEffects({});\n",
            get(r"Control Panel\Desktop\WindowMetrics", "MinAnimate", 1),
            // Best-performance only matters when the user turned effects off; keep effects on otherwise.
            "1"
        ));
    }
    if ids.contains(&"faster-menus") {
        body.push_str(&format!("[JgSpi]::MenuDelay([uint32]{});\n", get(r"Control Panel\Desktop", "MenuShowDelay", 400)));
    }
    if ids.contains(&"fast-key-repeat") {
        body.push_str(&format!(
            "[JgSpi]::KeyDelay([uint32]{}); [JgSpi]::KeySpeed([uint32]{});\n",
            get(r"Control Panel\Keyboard", "KeyboardDelay", 1),
            get(r"Control Panel\Keyboard", "KeyboardSpeed", 31)
        ));
    }
    if ids.contains(&"no-mouse-acceleration") {
        body.push_str(&format!(
            "[JgSpi]::Mouse({}, {}, {});\n",
            get(r"Control Panel\Mouse", "MouseSpeed", 1),
            get(r"Control Panel\Mouse", "MouseThreshold1", 6),
            get(r"Control Panel\Mouse", "MouseThreshold2", 10)
        ));
    }
    if ids.iter().any(|id| matches!(*id, "no-transparency" | "dark-mode")) {
        body.push_str("[JgSpi]::Colors();\n");
    }
    Some(format!("try {{ Add-Type -TypeDefinition @'\n{SPI_SRC}\n'@ -ErrorAction Stop }} catch {{}}\ntry {{\n{body}}} catch {{}}\n'ok'"))
}

/// Restarts Explorer so taskbar and Explorer tweaks show up.
pub fn restart_explorer() -> std::result::Result<(), String> {
    let r = crate::elevated::execute(
        &crate::elevated::Job { ops: vec![Op::PowerShell { script: "Stop-Process -Name explorer -Force; Start-Sleep -Milliseconds 800; if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }".into() }] },
        &mut crate::registry::WinRegistry,
    );
    match r.first() {
        Some(x) if x.ok => Ok(()),
        Some(x) => Err(x.message.clone()),
        None => Err("nothing ran".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_tweaks_write_the_same_value() {
        // Undo restores what was there before: two tweaks owning one value would fight.
        let c = TweakCatalog::bundled().unwrap();
        let mut seen = std::collections::HashMap::new();
        for t in &c.tweaks {
            for v in &t.values {
                let k = (format!("{:?}", v.hive), v.key.to_lowercase(), v.name.to_lowercase());
                if let Some(other) = seen.insert(k.clone(), t.id.clone()) {
                    panic!("{} and {other} both write {k:?}", t.id);
                }
            }
        }
    }

    #[test]
    fn live_refresh_targets_only_appearance() {
        assert!(live_refresh_script(&["no-telemetry-tasks", "gpu-scheduling"]).is_none());
        let s = live_refresh_script(&["fewer-animations", "no-mouse-acceleration", "dark-mode"]).unwrap();
        assert!(s.contains("Add-Type") && s.contains("[JgSpi]::Animation(") && s.contains("[JgSpi]::Mouse(") && s.contains("[JgSpi]::Colors();"));
        assert!(!s.contains("[JgSpi]::MenuDelay("));
        // Faster submenus wasn't in the set.
        assert!(live_refresh_script(&["faster-menus"]).unwrap().contains("[JgSpi]::MenuDelay("));
    }
    use crate::{elevated, registry::MemRegistry};

    fn t(json: &str) -> Tweak {
        serde_json::from_str(json).unwrap()
    }

    const EXT: &str = r#"{"id":"ext","group":"explorer","name":{"es":"a","en":"a"},"description":{"es":"a","en":"a"},"restart":"explorer",
        "values":[{"hive":"HKCU","key":"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced","name":"HideFileExt","on":0,"default":1}]}"#;

    /// Store packages Windows needs: removing them breaks the Store, winget, games or the shell.
    const NEVER: &[&str] = &[
        "Microsoft.WindowsStore",
        "Microsoft.DesktopAppInstaller",
        "Microsoft.StorePurchaseApp",
        "Microsoft.Services.Store.Engagement",
        "Microsoft.Xbox.TCUI",
        "Microsoft.XboxIdentityProvider",
        "Microsoft.XboxSpeechToTextOverlay",
        "Microsoft.GamingServices",
        "Microsoft.Windows.Photos",
        "Microsoft.WindowsCalculator",
        "Microsoft.WindowsNotepad",
        "Microsoft.WindowsTerminal",
        "Microsoft.ScreenSketch",
        "Microsoft.Paint",
        "Microsoft.WindowsCamera",
        "Microsoft.MicrosoftEdge.Stable",
        "Microsoft.MicrosoftEdge",
        "Microsoft.SecHealthUI",
        "Microsoft.WidgetsPlatformRuntime",
        "Microsoft.Advertising.Xaml",
        "Microsoft.HEVCVideoExtension",
        "Microsoft.HEIFImageExtension",
        "Microsoft.VP9VideoExtensions",
        "Microsoft.WebMediaExtensions",
        "Microsoft.WebpImageExtension",
        "Microsoft.RawImageExtension",
        "Microsoft.AV1VideoExtension",
        "Microsoft.AAD.BrokerPlugin",
        "Microsoft.AccountsControl",
        "Microsoft.Windows.CloudExperienceHost",
        "Microsoft.Windows.ShellExperienceHost",
        "Microsoft.Windows.StartMenuExperienceHost",
        "Microsoft.LockApp",
        "MicrosoftWindows.Client.CBS",
        "MicrosoftWindows.Client.Core",
        "MicrosoftWindows.Client.CoreAI",
        "Microsoft.OneDriveSync",
        "Microsoft.Windows.ParentalControls",
    ];

    #[test]
    fn bundled_tweaks_are_valid() {
        let c = TweakCatalog::bundled().unwrap_or_else(|e| panic!("{e}"));
        assert!(c.tweaks.len() >= 15);
        assert!(!c.appx.is_empty());
        let groups: Vec<&str> = c.groups.iter().map(|g| g.id.as_str()).collect();
        let mut ids = std::collections::HashSet::new();
        for tw in &c.tweaks {
            assert!(groups.contains(&tw.group.as_str()), "{}: unknown group", tw.id);
            assert!(ids.insert(tw.id.as_str()), "{}: duplicate", tw.id);
            assert!(!tw.values.is_empty() || !tw.tasks.is_empty(), "{}: nothing to do", tw.id);
            for task in &tw.tasks {
                assert!(crate::elevated::safe_task_path(task), "{}: bad task path {task}", tw.id);
            }
            assert!(tw.tasks.is_empty() || tw.admin(), "{}: task tweak must be admin", tw.id);
            if let Some(k) = &tw.requires_key {
                assert!(tw.values.iter().all(|v| v.hive == Hive::LocalMachine && v.key.eq_ignore_ascii_case(k)), "{}: values outside its required key", tw.id);
            }
        }
        let mut names = std::collections::HashSet::new();
        for a in &c.appx {
            assert!(names.insert(a.name.as_str()), "{}: duplicate app", a.name);
            assert!(["promo", "microsoft", "xbox", "communication", "ai", "media"].contains(&a.category.as_str()), "{}: category", a.name);
            assert!(!(a.recommended && a.opt_in), "{}: recommended and opt-in", a.name);
            assert!(a.name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' || ch == '-'), "{}: bad package name", a.name);
            // Never offer to remove what Windows needs.
            assert!(
                !(NEVER.iter().any(|n| n.eq_ignore_ascii_case(&a.name))
                    || ["Microsoft.VCLibs", "Microsoft.UI.Xaml", "Microsoft.NET.Native", "Microsoft.WindowsAppRuntime"].iter().any(|p| a.name.starts_with(p))),
                "{}: must stay",
                a.name
            );
        }
    }

    #[test]
    fn services_that_are_not_there_are_left_alone() {
        let tw = t(
            r#"{"id":"svc","group":"privacy","name":{"es":"a","en":"a"},"description":{"es":"a","en":"a"},"restart":"reboot","requiresKey":"SYSTEM\\CurrentControlSet\\Services\\DiagTrack",
            "values":[{"hive":"HKLM","key":"SYSTEM\\CurrentControlSet\\Services\\DiagTrack","name":"Start","on":4,"default":2}]}"#,
        );
        let mut reg = MemRegistry::default();
        assert!(!available(&tw, &reg));
        assert!(plan(&tw, true, &reg, &mut TweakState::default()).is_empty());
        reg.set(Hive::LocalMachine, r"SYSTEM\CurrentControlSet\Services\DiagTrack", "Start", &RegValue::Dword(2)).unwrap();
        assert!(available(&tw, &reg));
        assert_eq!(plan(&tw, true, &reg, &mut TweakState::default()).len(), 1);
    }

    #[test]
    fn undo_restores_what_was_there() {
        let tw = t(EXT);
        let mut reg = MemRegistry::default();
        let mut st = TweakState::default();
        // This PC had extensions hidden explicitly (1).
        reg.set(Hive::CurrentUser, &tw.values[0].key, "HideFileExt", &RegValue::Dword(1)).unwrap();
        assert!(!is_on(&tw, &reg));
        elevated::execute(&elevated::Job { ops: plan(&tw, true, &reg, &mut st) }, &mut reg);
        assert!(is_on(&tw, &reg));
        // applying twice keeps the original saved value
        let again = plan(&tw, true, &reg, &mut st);
        elevated::execute(&elevated::Job { ops: again }, &mut reg);
        elevated::execute(&elevated::Job { ops: plan(&tw, false, &reg, &mut st) }, &mut reg);
        st.forget(&tw);
        assert_eq!(reg.get(Hive::CurrentUser, &tw.values[0].key, "HideFileExt"), Some(RegValue::Dword(1)));
        assert!(st.saved.is_empty());
    }

    #[test]
    fn undo_deletes_values_that_were_absent() {
        let tw = t(EXT);
        let mut reg = MemRegistry::default();
        let mut st = TweakState::default();
        elevated::execute(&elevated::Job { ops: plan(&tw, true, &reg, &mut st) }, &mut reg);
        elevated::execute(&elevated::Job { ops: plan(&tw, false, &reg, &mut st) }, &mut reg);
        assert_eq!(reg.get(Hive::CurrentUser, &tw.values[0].key, "HideFileExt"), None);
    }

    #[test]
    fn machine_values_need_admin() {
        let tw = t(r#"{"id":"lp","group":"system","name":{"es":"a","en":"a"},"description":{"es":"a","en":"a"},"restart":"none",
            "values":[{"hive":"HKLM","key":"SYSTEM\\CurrentControlSet\\Control\\FileSystem","name":"LongPathsEnabled","on":1,"default":0},
                      {"hive":"HKCU","key":"Software\\X","name":"Y","on":1}]}"#);
        assert!(tw.admin());
        let reg = MemRegistry::default();
        let (user, admin) = split_by_hive(plan(&tw, true, &reg, &mut TweakState::default()));
        assert_eq!(user.len(), 1);
        assert_eq!(admin.len(), 1);
        // Policies need admin even under HKCU.
        assert!(needs_admin(Hive::CurrentUser, r"Software\Policies\Microsoft\Windows\Explorer"));
        assert!(!needs_admin(Hive::CurrentUser, r"Software\Microsoft\Windows"));
    }

    #[test]
    fn appx_scripts_strip_quotes() {
        assert_eq!(appx_remove_script("Microsoft.BingNews'; rm -r C:\\"), "Get-AppxPackage -Name 'Microsoft.BingNewsrm-rC' | Remove-AppxPackage");
        assert_eq!(safe_package_name("x\u{2019}); evil"), "xevil");
        assert!(appx_list_script(&["A".into(), "B".into()]).contains("@('A','B')"));
    }

    #[test]
    fn turning_on_what_was_already_on_can_still_be_turned_off() {
        // On already, from before JG Reboots; a recipe turns it "on" again.
        let tw = t(EXT);
        let mut reg = MemRegistry::default();
        let mut st = TweakState::default();
        reg.set(Hive::CurrentUser, &tw.values[0].key, "HideFileExt", &RegValue::Dword(0)).unwrap();
        elevated::execute(&elevated::Job { ops: plan(&tw, true, &reg, &mut st) }, &mut reg);
        elevated::execute(&elevated::Job { ops: plan(&tw, false, &reg, &mut st) }, &mut reg);
        assert!(!is_on(&tw, &reg));
    }

    #[test]
    fn an_undo_that_did_not_run_keeps_the_original_values() {
        let tw = t(r#"{"id":"svc","group":"privacy","name":{"es":"a","en":"a"},"description":{"es":"a","en":"a"},"restart":"reboot",
            "values":[{"hive":"HKLM","key":"SYSTEM\\Svc","name":"Start","on":4,"default":2}]}"#);
        let mut reg = MemRegistry::default();
        let mut st = TweakState::default();
        // This PC had it on manual (3), not Windows' 2.
        reg.set(Hive::LocalMachine, r"SYSTEM\Svc", "Start", &RegValue::Dword(3)).unwrap();
        elevated::execute(&elevated::Job { ops: plan(&tw, true, &reg, &mut st) }, &mut reg);
        // The user says no to the administrator prompt: this undo never runs.
        let _ = plan(&tw, false, &reg, &mut st);
        // The next one does, and it still restores this PC's own value.
        elevated::execute(&elevated::Job { ops: plan(&tw, false, &reg, &mut st) }, &mut reg);
        assert_eq!(reg.get(Hive::LocalMachine, r"SYSTEM\Svc", "Start"), Some(RegValue::Dword(3)));
    }
}
