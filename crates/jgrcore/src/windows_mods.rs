//! "Optimized Windows": playbooks and image builders the user may want after a clean install
//! (AtlasOS, ReviOS, tiny11 Builder…). The app only describes them and opens their official
//! pages; it never downloads, hosts or runs any of them, and never offers prebuilt images.

use serde::{Deserialize, Serialize};

use crate::{catalog::Localized, Error, Result};

pub const BUNDLED: &str = include_str!("../../../catalog/windows-mods.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsMods {
    pub format: String,
    pub version: u32,
    pub items: Vec<WindowsMod>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsMod {
    pub id: String,
    pub name: String,
    /// playbook (applied on an installed Windows), isoBuilder (makes an installer from the
    /// official ISO) or tool (a script for the current Windows).
    pub kind: String,
    /// easy, medium or advanced.
    pub level: String,
    /// What happens to Microsoft Defender: kept, optional or offByDefault.
    pub defender: String,
    pub site: String,
    pub github: String,
    pub windows: Localized,
    pub summary: Localized,
    pub risk: Localized,
    pub reversible: Localized,
}

impl WindowsMods {
    pub fn bundled() -> Result<Self> {
        let c: WindowsMods = serde_json::from_str(BUNDLED).map_err(|e| Error::Catalog(format!("windows-mods: {e}")))?;
        c.validate()?;
        Ok(c)
    }

    /// The only links the app opens for this list.
    pub fn urls(&self) -> impl Iterator<Item = &str> {
        self.items.iter().flat_map(|m| [m.site.as_str(), m.github.as_str()])
    }

    pub fn validate(&self) -> Result<()> {
        let mut errs = Vec::new();
        for m in &self.items {
            for u in [&m.site, &m.github] {
                if !u.starts_with("https://") || u.contains(char::is_whitespace) {
                    errs.push(format!("{}: bad link {u}", m.id));
                }
            }
            if !m.github.starts_with("https://github.com/") {
                errs.push(format!("{}: source must be on GitHub", m.id));
            }
            if !["playbook", "isoBuilder", "tool"].contains(&m.kind.as_str()) {
                errs.push(format!("{}: unknown kind", m.id));
            }
            if !["easy", "medium", "advanced"].contains(&m.level.as_str()) {
                errs.push(format!("{}: unknown level", m.id));
            }
            if !["kept", "optional", "offByDefault"].contains(&m.defender.as_str()) {
                errs.push(format!("{}: unknown defender state", m.id));
            }
            for l in [&m.windows, &m.summary, &m.risk, &m.reversible] {
                if l.get("es").is_none() || l.get("en").is_none() {
                    errs.push(format!("{}: es/en text missing", m.id));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_list_is_valid_and_links_only() {
        let c = WindowsMods::bundled().unwrap();
        assert!(c.items.iter().any(|m| m.id == "atlasos"));
        // Only official pages: no direct downloads of images or installers.
        for u in c.urls() {
            let l = u.to_ascii_lowercase();
            assert!(!l.ends_with(".iso") && !l.ends_with(".exe") && !l.contains("/releases/download/"), "{u}");
        }
    }
}
