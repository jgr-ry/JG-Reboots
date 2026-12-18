//! The app catalog: categories, packs (ready-made selections) and apps.
//!
//! The catalog ships inside the app (`catalog/catalog.json`) and is validated when it is
//! loaded: a broken catalog is a bug we want to see in tests, not a blank screen.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Text in several languages. `es` is required; anything missing falls back to it.
pub type Localized = BTreeMap<String, String>;

pub const FORMAT: &str = "jgr-catalog";
pub const VERSION: u32 = 1;

/// The catalog bundled with this build.
pub const BUNDLED: &str = include_str!("../../../catalog/catalog.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub format: String,
    pub version: u32,
    /// Date of the last change (YYYY-MM-DD), shown in Settings.
    pub updated: String,
    pub categories: Vec<Category>,
    pub packs: Vec<Pack>,
    pub apps: Vec<App>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    /// Name of a UI glyph.
    pub icon: String,
    pub name: Localized,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    pub id: String,
    pub icon: String,
    pub name: Localized,
    pub description: Localized,
    pub apps: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct App {
    /// Stable id used in profiles (never reuse or rename one: saved profiles point at it).
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub category: String,
    pub homepage: String,
    pub description: Localized,
    pub source: Source,
    /// Tile color for the app's monogram.
    pub color: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Its installer always shows windows: it goes last in a batch and the UI warns about it.
    #[serde(default)]
    pub interactive: bool,
    /// Official icon: an https URL on the vendor's site, or "builtin:<name>" for icons that
    /// ship with JG Reboots (only JoseGR's own apps). Without it, the homepage's icon is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Something the user should know before installing (in the UI's languages).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Localized>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Source {
    /// A package from the community winget repository.
    #[serde(rename_all = "camelCase")]
    Winget {
        id: String,
        /// "user" or "machine" when the package must be installed with that scope.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<String>,
        /// Which of the package's installers to use, when the default pick is wrong
        /// (`exe` for DirectX, whose x64 manifest also lists a Store package without d3dx9).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        installer_type: Option<String>,
    },
    /// An app published with Tauri's updater (Astra, Astra Zip): `manifest` is its
    /// `latest.json`, and the installer must carry a valid minisign signature for `pubkey`.
    #[serde(rename_all = "camelCase")]
    TauriUpdater {
        manifest: String,
        pubkey: String,
        /// Name in "Apps & features", used to tell whether it is installed.
        display_name: String,
        #[serde(default = "default_nsis_args")]
        args: Vec<String>,
    },
    /// Not installable silently (GPU drivers, which pick the right package for the card on
    /// the vendor's site): the app opens the official download page instead.
    #[serde(rename_all = "camelCase")]
    Link { url: String },
    /// An installer published on the app's official GitHub repository (not in winget): the
    /// newest stable release's asset named like `asset` (`*` = version), run with `args`.
    #[serde(rename_all = "camelCase")]
    GithubRelease {
        repo: String,
        asset: String,
        #[serde(default)]
        args: Vec<String>,
        /// Start of its name in "Apps & features", used to tell whether it is installed.
        display_name: String,
    },
}

impl Source {
    /// Whether a batch can install it without the user going to a website.
    pub fn installable(&self) -> bool {
        !matches!(self, Source::Link { .. })
    }
}

fn default_nsis_args() -> Vec<String> {
    vec!["/S".into()]
}

impl Catalog {
    pub fn bundled() -> Result<Self> {
        Self::parse(BUNDLED)
    }

    pub fn parse(json: &str) -> Result<Self> {
        let c: Catalog = serde_json::from_str(json).map_err(|e| Error::Catalog(e.to_string()))?;
        c.validate()?;
        Ok(c)
    }

    pub fn app(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|a| a.id == id)
    }

    /// Every problem in one message, so a catalog edit can be fixed in one go.
    pub fn validate(&self) -> Result<()> {
        let mut errs = Vec::new();
        if self.format != FORMAT {
            errs.push(format!("format must be \"{FORMAT}\""));
        }
        if self.version != VERSION {
            errs.push(format!("unsupported version {}", self.version));
        }
        let mut cats = HashSet::new();
        for c in &self.categories {
            if !cats.insert(c.id.as_str()) {
                errs.push(format!("duplicate category {}", c.id));
            }
            check_localized(&mut errs, &format!("category {}", c.id), &c.name);
        }
        let mut ids = HashSet::new();
        let mut winget_ids = HashSet::new();
        for a in &self.apps {
            let at = format!("app {}", a.id);
            if !valid_id(&a.id) {
                errs.push(format!("{at}: id must be lowercase letters, digits and '-'"));
            }
            if !ids.insert(a.id.as_str()) {
                errs.push(format!("duplicate {at}"));
            }
            if !cats.contains(a.category.as_str()) {
                errs.push(format!("{at}: unknown category {}", a.category));
            }
            if !a.homepage.starts_with("https://") {
                errs.push(format!("{at}: homepage must be https"));
            }
            if !valid_color(&a.color) {
                errs.push(format!("{at}: color must be #rrggbb"));
            }
            check_localized(&mut errs, &at, &a.description);
            if let Some(i) = &a.icon {
                if !(i.starts_with("https://") || i.strip_prefix("builtin:").is_some_and(valid_id)) {
                    errs.push(format!("{at}: icon must be https:// or builtin:<id>"));
                }
            }
            if let Some(n) = &a.note {
                check_localized(&mut errs, &format!("{at} note"), n);
            }
            match &a.source {
                Source::Winget { id, scope, installer_type } => {
                    if installer_type.as_deref().is_some_and(|t| !crate::winget::INSTALLER_TYPES.contains(&t)) {
                        errs.push(format!("{at}: unknown installer type"));
                    }
                    if !crate::winget::valid_package_id(id) {
                        errs.push(format!("{at}: invalid winget id {id}"));
                    }
                    if !winget_ids.insert(id.as_str()) {
                        errs.push(format!("{at}: winget id {id} used twice"));
                    }
                    if let Some(s) = scope {
                        if s != "user" && s != "machine" {
                            errs.push(format!("{at}: scope must be user or machine"));
                        }
                    }
                }
                Source::TauriUpdater { manifest, pubkey, display_name, .. } => {
                    if !manifest.starts_with("https://") {
                        errs.push(format!("{at}: manifest must be https"));
                    }
                    if crate::install::decode_pubkey(pubkey).is_err() {
                        errs.push(format!("{at}: pubkey is not a valid minisign key"));
                    }
                    if display_name.trim().is_empty() {
                        errs.push(format!("{at}: displayName is empty"));
                    }
                }
                Source::Link { url } => {
                    if !url.starts_with("https://") {
                        errs.push(format!("{at}: link must be https"));
                    }
                }
                Source::GithubRelease { repo, asset, display_name, args } => {
                    if !crate::github::valid_repo(repo) {
                        errs.push(format!("{at}: invalid GitHub repo {repo}"));
                    }
                    if !crate::github::valid_pattern(asset) {
                        errs.push(format!("{at}: invalid asset name {asset}"));
                    }
                    if display_name.trim().len() < 3 {
                        errs.push(format!("{at}: displayName is too short"));
                    }
                    // Without silent switches an exe opens its wizard: the app must say so.
                    if args.is_empty() && !asset.to_ascii_lowercase().ends_with(".msi") && !a.interactive {
                        errs.push(format!("{at}: no silent arguments, mark it interactive"));
                    }
                }
            }
        }
        let mut packs = HashSet::new();
        for p in &self.packs {
            if !packs.insert(p.id.as_str()) {
                errs.push(format!("duplicate pack {}", p.id));
            }
            check_localized(&mut errs, &format!("pack {}", p.id), &p.name);
            check_localized(&mut errs, &format!("pack {}", p.id), &p.description);
            if p.apps.is_empty() {
                errs.push(format!("pack {} is empty", p.id));
            }
            for a in &p.apps {
                match self.apps.iter().find(|x| &x.id == a) {
                    None => errs.push(format!("pack {}: unknown app {a}", p.id)),
                    Some(x) if !x.source.installable() => errs.push(format!("pack {}: {a} cannot be installed in a batch", p.id)),
                    _ => {}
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

fn check_localized(errs: &mut Vec<String>, at: &str, l: &Localized) {
    for lang in ["es", "en"] {
        if l.get(lang).is_none_or(|s| s.trim().is_empty()) {
            errs.push(format!("{at}: missing \"{lang}\" text"));
        }
    }
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn valid_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_catalog_is_valid() {
        let c = Catalog::bundled().unwrap_or_else(|e| panic!("{e}"));
        assert!(c.apps.len() >= 30, "the v1 catalog should be substantial");
        for cat in &c.categories {
            assert!(c.apps.iter().any(|a| a.category == cat.id), "category {} has no apps", cat.id);
        }
    }

    #[test]
    fn validation_reports_every_problem() {
        let json = r##"{
          "format":"jgr-catalog","version":1,"updated":"2026-10-23",
          "categories":[{"id":"x","icon":"globe","name":{"es":"X","en":"X"}}],
          "packs":[{"id":"p","icon":"star","name":{"es":"P","en":"P"},"description":{"es":"d","en":"d"},"apps":["nope"]}],
          "apps":[
            {"id":"Bad Id","name":"A","publisher":"P","category":"y","homepage":"http://a","description":{"es":"a"},
             "source":{"type":"winget","id":"A.A"},"color":"red"},
            {"id":"b","name":"B","publisher":"P","category":"x","homepage":"https://b","description":{"es":"b","en":"b"},
             "source":{"type":"winget","id":"A.A","scope":"all"},"color":"#112233"}
          ]}"##;
        let e = Catalog::parse(json).unwrap_err().to_string();
        for needle in ["id must be lowercase", "unknown category y", "homepage must be https", "color must be", "missing \"en\"", "used twice", "scope must be", "unknown app nope"]
        {
            assert!(e.contains(needle), "missing '{needle}' in: {e}");
        }
    }
}
