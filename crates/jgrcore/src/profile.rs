//! Saved profiles: a name and a list of catalog app ids.
//!
//! They live in `profiles.json` (versioned, written atomically, never reset silently) and
//! travel between PCs as `.jgr` files.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{catalog::Catalog, fsutil, queue::now_ms, Error, Result};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub apps: Vec<String>,
    pub created_ms: u64,
    pub updated_ms: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoreFile {
    version: u32,
    profiles: Vec<Profile>,
}

const STORE_VERSION: u32 = 1;

/// The `.jgr` export format.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileFile {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub apps: Vec<String>,
    #[serde(default)]
    pub exported_with: String,
}

pub const PROFILE_FORMAT: &str = "jgr-profile";
pub const MAX_NAME: usize = 60;

/// What an import found.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub profile: Profile,
    /// Ids in the file that this catalog doesn't know (kept out of the profile).
    pub unknown: Vec<String>,
}

pub struct ProfileStore {
    path: PathBuf,
    profiles: Vec<Profile>,
}

impl ProfileStore {
    /// Opens the store. A file that can't be read is moved aside (`.corrupt-N`) and
    /// reported, never overwritten.
    pub fn open(path: &Path) -> (Self, Option<String>) {
        let mut warning = None;
        let profiles = match std::fs::read_to_string(path) {
            Ok(s) => match serde_json::from_str::<StoreFile>(&s) {
                Ok(f) if f.version <= STORE_VERSION => f.profiles,
                Ok(f) => {
                    let moved = fsutil::quarantine(path);
                    warning = Some(format!(
                        "profiles.json is from a newer version ({}); it was kept as {}",
                        f.version,
                        moved.map(|p| p.display().to_string()).unwrap_or_else(|| "?".into())
                    ));
                    Vec::new()
                }
                Err(e) => {
                    let moved = fsutil::quarantine(path);
                    warning = Some(format!(
                        "profiles.json could not be read ({e}); it was kept as {}",
                        moved.map(|p| p.display().to_string()).unwrap_or_else(|| "?".into())
                    ));
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        };
        (ProfileStore { path: path.to_path_buf(), profiles }, warning)
    }

    pub fn list(&self) -> &[Profile] {
        &self.profiles
    }

    fn save(&self) -> Result<()> {
        let f = StoreFile { version: STORE_VERSION, profiles: self.profiles.clone() };
        let json = serde_json::to_vec_pretty(&f).map_err(|e| Error::Other(e.to_string()))?;
        fsutil::write_atomic(&self.path, &json)?;
        Ok(())
    }

    /// Creates a profile, or replaces the apps and name of an existing one (`id` given).
    pub fn upsert(&mut self, id: Option<&str>, name: &str, apps: &[String], catalog: &Catalog) -> Result<Profile> {
        let name = clean_name(name)?;
        let apps = clean_apps(apps, catalog);
        if apps.is_empty() {
            return Err(Error::Profile("a profile needs at least one app".into()));
        }
        let now = now_ms();
        let p = match id.and_then(|id| self.profiles.iter_mut().find(|p| p.id == id)) {
            Some(p) => {
                p.name = name;
                p.apps = apps;
                p.updated_ms = now;
                p.clone()
            }
            None => {
                let p = Profile { id: new_id(&self.profiles), name: self.unique_name(&name), apps, created_ms: now, updated_ms: now };
                self.profiles.push(p.clone());
                p
            }
        };
        self.save()?;
        Ok(p)
    }

    pub fn delete(&mut self, id: &str) -> Result<()> {
        let before = self.profiles.len();
        self.profiles.retain(|p| p.id != id);
        if self.profiles.len() == before {
            return Err(Error::Profile("no such profile".into()));
        }
        self.save()
    }

    pub fn export(&self, id: &str) -> Result<String> {
        let p = self.profiles.iter().find(|p| p.id == id).ok_or_else(|| Error::Profile("no such profile".into()))?;
        let f = ProfileFile {
            format: PROFILE_FORMAT.into(),
            version: 1,
            name: p.name.clone(),
            apps: p.apps.clone(),
            exported_with: format!("JG Reboots {}", env!("CARGO_PKG_VERSION")),
        };
        serde_json::to_string_pretty(&f).map_err(|e| Error::Other(e.to_string()))
    }

    /// Adds the profile in a `.jgr` file. Apps this catalog doesn't know are left out and
    /// listed, so a profile from a newer version still imports.
    pub fn import(&mut self, json: &str, catalog: &Catalog) -> Result<Imported> {
        let f: ProfileFile = serde_json::from_str(json).map_err(|_| Error::Profile("not a JG Reboots profile".into()))?;
        if f.format != PROFILE_FORMAT {
            return Err(Error::Profile("not a JG Reboots profile".into()));
        }
        if f.version > 1 {
            return Err(Error::Profile(format!("made with a newer version (format {})", f.version)));
        }
        let unknown: Vec<String> = f.apps.iter().filter(|a| catalog.app(a).is_none()).cloned().collect();
        let profile = self.upsert(None, &f.name, &f.apps, catalog)?;
        Ok(Imported { profile, unknown })
    }

    fn unique_name(&self, name: &str) -> String {
        if !self.profiles.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
            return name.to_string();
        }
        (2..).map(|n| format!("{name} ({n})")).find(|c| !self.profiles.iter().any(|p| p.name.eq_ignore_ascii_case(c))).unwrap()
    }
}

fn clean_name(name: &str) -> Result<String> {
    let n: String = name.trim().chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
    if n.is_empty() {
        return Err(Error::Profile("the profile needs a name".into()));
    }
    Ok(n)
}

/// Known, installable, without duplicates, in the given order.
fn clean_apps(apps: &[String], catalog: &Catalog) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in apps {
        if catalog.app(a).is_some_and(|x| x.source.installable()) && !out.contains(a) {
            out.push(a.clone());
        }
    }
    out
}

fn new_id(existing: &[Profile]) -> String {
    let base = format!("p{:x}", now_ms());
    let mut id = base.clone();
    let mut n = 1;
    while existing.iter().any(|p| p.id == id) {
        n += 1;
        id = format!("{base}-{n}");
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn create_edit_delete_and_persist() {
        let c = Catalog::bundled().unwrap();
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("profiles.json");
        let (mut st, w) = ProfileStore::open(&path);
        assert!(w.is_none());
        let p = st.upsert(None, "  Mi PC  ", &s(&["chrome", "vlc", "chrome", "does-not-exist", "nvidia-app"]), &c).unwrap();
        assert_eq!(p.name, "Mi PC");
        assert_eq!(p.apps, ["chrome", "vlc"], "duplicates, unknown and non-installable apps are dropped");
        let p2 = st.upsert(None, "mi pc", &s(&["git"]), &c).unwrap();
        assert_eq!(p2.name, "mi pc (2)");
        st.upsert(Some(&p.id), "Mi PC", &s(&["git", "vscode"]), &c).unwrap();

        let (st2, _) = ProfileStore::open(&path);
        assert_eq!(st2.list().len(), 2);
        assert_eq!(st2.list()[0].apps, ["git", "vscode"]);

        st.delete(&p2.id).unwrap();
        assert!(st.delete(&p2.id).is_err());
        assert!(st.upsert(None, "", &s(&["git"]), &c).is_err());
        assert!(st.upsert(None, "x", &s(&["nope"]), &c).is_err());
    }

    #[test]
    fn export_import_round_trip_keeps_unknown_apart() {
        let c = Catalog::bundled().unwrap();
        let d = tempfile::tempdir().unwrap();
        let (mut a, _) = ProfileStore::open(&d.path().join("a.json"));
        let p = a.upsert(None, "Gaming", &s(&["steam", "discord"]), &c).unwrap();
        let json = a.export(&p.id).unwrap();
        assert!(json.contains("\"format\": \"jgr-profile\""));

        let (mut b, _) = ProfileStore::open(&d.path().join("b.json"));
        let newer = json.replace("\"discord\"", "\"discord\", \"app-from-the-future\"");
        let imp = b.import(&newer, &c).unwrap();
        assert_eq!(imp.profile.apps, ["steam", "discord"]);
        assert_eq!(imp.unknown, ["app-from-the-future"]);

        assert!(b.import("{\"format\":\"other\",\"version\":1,\"name\":\"x\",\"apps\":[]}", &c).is_err());
        assert!(b.import("not json", &c).is_err());
        assert!(b.import(&json.replace("\"version\": 1", "\"version\": 9"), &c).is_err());
    }

    #[test]
    fn a_corrupt_store_is_kept_aside() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("profiles.json");
        std::fs::write(&path, "{ broken").unwrap();
        let (st, w) = ProfileStore::open(&path);
        assert!(st.list().is_empty());
        assert!(w.unwrap().contains("corrupt-1"));
        assert_eq!(std::fs::read_to_string(d.path().join("profiles.json.corrupt-1")).unwrap(), "{ broken");
    }
}
