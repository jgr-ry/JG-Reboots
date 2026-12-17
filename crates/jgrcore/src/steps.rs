//! Steps: what a batch (or a recipe) does, one after another. Installing an app is one
//! kind of step; tweaks, scripts, restoring a config backup and restarting are others.

use serde::{Deserialize, Serialize};

use crate::{
    catalog::{Catalog, Source},
    install::{InstallEvent, InstallOutcome},
    maintenance::MaintenanceCatalog,
    queue::CancelToken,
    scripts::Script,
    tweaks::TweakCatalog,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Step {
    /// Install a catalog app.
    App { id: String },
    /// Download a catalog app's installer into the package cache, without installing it.
    Download { id: String },
    /// Turn a tweak on or off.
    Tweak { id: String, enable: bool },
    /// Remove a preinstalled Store app.
    RemoveAppx { name: String },
    /// Keep Windows from installing these Store apps for accounts created later (admin).
    RemoveProvisioned { names: Vec<String> },
    /// Uninstall a desktop program: `id` is a program id (`HKLM\...\Uninstall\X`) or
    /// `bloat:<id>` for every installed program matching that entry of bloat.json.
    /// `name` is what to show (the program may be gone by the time it is read).
    Uninstall { id: String, name: String },
    /// Run one of the bundled upkeep actions (`maintenance.json`).
    Maintenance { id: String },
    /// Run one of the user's scripts.
    Script { id: String },
    /// Put back the app settings saved in a config backup.
    Restore { path: String },
    /// Restart Windows and carry on afterwards.
    Reboot,
}

impl Step {
    pub fn kind(&self) -> &'static str {
        match self {
            Step::App { .. } => "app",
            Step::Download { .. } => "download",
            Step::Tweak { .. } => "tweak",
            Step::RemoveAppx { .. } => "removeAppx",
            Step::RemoveProvisioned { .. } => "removeProvisioned",
            Step::Uninstall { .. } => "uninstall",
            Step::Maintenance { .. } => "maintenance",
            Step::Script { .. } => "script",
            Step::Restore { .. } => "restore",
            Step::Reboot => "reboot",
        }
    }

    /// The id it refers to ("" for a restart).
    pub fn ref_id(&self) -> String {
        match self {
            Step::App { id } | Step::Download { id } | Step::Tweak { id, .. } | Step::Script { id } | Step::Maintenance { id } => id.clone(),
            Step::RemoveAppx { name } => name.clone(),
            Step::RemoveProvisioned { names } => names.join(","),
            Step::Uninstall { id, .. } => id.clone(),
            Step::Restore { path } => path.clone(),
            Step::Reboot => String::new(),
        }
    }
}

/// A step with what the queue and the log need to know about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub step: Step,
    pub name: String,
    /// For the log: where it comes from or what it runs.
    pub detail: String,
    /// Its installer opens windows (goes last when ordering apps).
    pub interactive: bool,
    /// Needs winget (fails at once if winget is missing).
    pub winget: bool,
}

/// Everything a step can refer to.
pub struct Context<'a> {
    pub catalog: &'a Catalog,
    pub tweaks: &'a TweakCatalog,
    pub scripts: &'a [Script],
    pub maintenance: &'a MaintenanceCatalog,
    /// "es" or "en", for tweak names.
    pub lang: &'a str,
}

impl Context<'_> {
    fn l(&self, m: &crate::catalog::Localized) -> String {
        m.get(self.lang).or_else(|| m.get("es")).cloned().unwrap_or_default()
    }

    /// Resolves a step, or explains why it can't run.
    pub fn task(&self, step: &Step) -> Result<Task, String> {
        let t = |name: String, detail: String| Task { step: step.clone(), name, detail, interactive: false, winget: false };
        match step {
            Step::App { id } | Step::Download { id } => {
                let a = self.catalog.app(id).ok_or_else(|| format!("unknown app {id}"))?;
                if !a.source.installable() {
                    return Err(format!("{} is installed from its website", a.name));
                }
                let (detail, winget) = match &a.source {
                    Source::Winget { id, scope, .. } => (format!("winget {id}{}", scope.as_ref().map(|s| format!(", {s}")).unwrap_or_default()), true),
                    Source::TauriUpdater { manifest, .. } => (format!("signed download, {manifest}"), false),
                    Source::Link { url } => (url.clone(), false),
                    Source::GithubRelease { repo, asset, .. } => (format!("github.com/{repo} · {asset}"), false),
                };
                if matches!(step, Step::Download { .. }) && !winget && !matches!(a.source, Source::TauriUpdater { .. } | Source::GithubRelease { .. }) {
                    return Err(format!("{} cannot be cached", a.name));
                }
                Ok(Task { step: step.clone(), name: a.name.clone(), detail, interactive: a.interactive && matches!(step, Step::App { .. }), winget })
            }
            Step::Tweak { id, enable } => {
                let tw = self.tweaks.tweak(id).ok_or_else(|| format!("unknown tweak {id}"))?;
                Ok(t(self.l(&tw.name), format!("tweak {id} {}", if *enable { "on" } else { "off" })))
            }
            Step::RemoveAppx { name } => {
                if !self.tweaks.appx.iter().any(|a| &a.name == name) {
                    return Err(format!("not in the Store app list: {name}"));
                }
                let label = self.tweaks.appx.iter().find(|a| &a.name == name).map(|a| self.l(&a.label)).unwrap_or_else(|| name.clone());
                Ok(t(label, format!("Remove-AppxPackage {name}")))
            }
            Step::RemoveProvisioned { names } => {
                // Only names from our own list: they end up in an elevated PowerShell script.
                if names.is_empty() || names.iter().any(|n| !self.tweaks.appx.iter().any(|a| &a.name == n)) {
                    return Err("not in the Store app list".into());
                }
                let label =
                    if self.lang == "en" { format!("Store apps for new accounts ({})", names.len()) } else { format!("Apps de Windows para cuentas nuevas ({})", names.len()) };
                Ok(t(label, format!("Remove-AppxProvisionedPackage {}", names.join(", "))))
            }
            Step::Uninstall { id, name } => {
                if !id.starts_with("bloat:") && crate::programs::key_of(id).is_none() {
                    return Err(format!("not a program: {id}"));
                }
                Ok(Task { step: step.clone(), name: name.clone(), detail: format!("uninstall {id}"), interactive: false, winget: false })
            }
            Step::Maintenance { id } => {
                let a = self.maintenance.action(id).ok_or_else(|| format!("unknown maintenance action {id}"))?;
                Ok(t(self.l(&a.name), format!("maintenance {id}{}", if a.admin { ", as administrator" } else { "" })))
            }
            Step::Script { id } => {
                let s = self.scripts.iter().find(|s| &s.id == id).ok_or_else(|| format!("unknown script {id}"))?;
                Ok(t(s.name.clone(), format!("{:?} script{}", s.shell, if s.admin { ", as administrator" } else { "" })))
            }
            Step::Restore { path } => {
                Ok(t(std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone()), format!("restore {path}")))
            }
            Step::Reboot => Ok(t("Reboot".into(), "restart Windows".into())),
        }
    }
}

/// Runs one step. Implementations return (never panic) and stop promptly on `cancel`.
/// `Step::Reboot` is handled by the queue itself and never reaches a runner.
pub trait StepRunner: Send + Sync {
    fn run(&self, task: &Task, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome;
}

/// Order for a plain app selection: as chosen, interactive installers last.
pub fn order_apps(tasks: Vec<Task>) -> Vec<Task> {
    let (mut quiet, loud): (Vec<_>, Vec<_>) = tasks.into_iter().partition(|t| !t.interactive);
    quiet.extend(loud);
    quiet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_serialize_with_a_type_tag() {
        let s = vec![Step::App { id: "vlc".into() }, Step::Tweak { id: "ext".into(), enable: true }, Step::Reboot];
        let j = serde_json::to_string(&s).unwrap();
        assert_eq!(j, r#"[{"type":"app","id":"vlc"},{"type":"tweak","id":"ext","enable":true},{"type":"reboot"}]"#);
        assert_eq!(serde_json::from_str::<Vec<Step>>(&j).unwrap(), s);
    }

    #[test]
    fn resolves_against_the_catalogs() {
        let c = Catalog::bundled().unwrap();
        let tw = TweakCatalog::bundled().unwrap();
        let m = MaintenanceCatalog::bundled().unwrap();
        let ctx = Context { catalog: &c, tweaks: &tw, scripts: &[], maintenance: &m, lang: "es" };
        let t = ctx.task(&Step::App { id: "chrome".into() }).unwrap();
        assert!(t.winget && t.detail.starts_with("winget Google.Chrome"));
        assert!(ctx.task(&Step::App { id: "nvidia-app".into() }).is_err());
        assert!(ctx.task(&Step::App { id: "nope".into() }).is_err());
        assert!(ctx.task(&Step::Script { id: "nope".into() }).is_err());
        assert!(!ctx.task(&Step::Download { id: "astra-zip".into() }).unwrap().winget);
        let first = &tw.tweaks[0];
        assert_eq!(ctx.task(&Step::Tweak { id: first.id.clone(), enable: true }).unwrap().name, first.name["es"]);
    }
}
