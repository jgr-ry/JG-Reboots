//! Recipes: named lists of steps (apps, tweaks, scripts, restores, restarts) made in the
//! recipe editor. They are stored in `recipes.json` and shared as `.jgr` files.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{queue::now_ms, steps::Step, Error, Result};

pub const RECIPE_FORMAT: &str = "jgr-recipe";
pub const MAX_STEPS: usize = 500;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub steps: Vec<Step>,
    pub created_ms: u64,
    pub updated_ms: u64,
}

#[derive(Serialize, Deserialize)]
struct StoreFile {
    version: u32,
    recipes: Vec<Recipe>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecipeFile {
    format: String,
    version: u32,
    name: String,
    #[serde(default)]
    description: String,
    steps: Vec<Step>,
}

pub struct RecipeStore {
    path: PathBuf,
    list: Vec<Recipe>,
}

impl RecipeStore {
    pub fn open(path: PathBuf) -> Self {
        let list = match std::fs::read_to_string(&path) {
            Ok(s) => serde_json::from_str::<StoreFile>(&s).map(|f| f.recipes).unwrap_or_else(|_| {
                let _ = crate::fsutil::quarantine(&path);
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        RecipeStore { path, list }
    }

    pub fn list(&self) -> &[Recipe] {
        &self.list
    }

    pub fn get(&self, id: &str) -> Option<&Recipe> {
        self.list.iter().find(|r| r.id == id)
    }

    fn save(&self) -> Result<()> {
        let json = serde_json::to_vec_pretty(&StoreFile { version: 1, recipes: self.list.clone() }).map_err(|e| Error::Other(e.to_string()))?;
        crate::fsutil::write_atomic(&self.path, &json)?;
        Ok(())
    }

    /// Creates (empty id) or updates a recipe. `check` says whether a step can run here.
    pub fn upsert(&mut self, mut r: Recipe, check: &dyn Fn(&Step) -> bool) -> Result<Recipe> {
        r.name = r.name.trim().chars().filter(|c| !c.is_control()).take(60).collect();
        r.description = r.description.trim().chars().take(400).collect();
        if r.name.is_empty() {
            return Err(Error::Other("the recipe needs a name".into()));
        }
        if r.steps.is_empty() {
            return Err(Error::Other("the recipe has no steps".into()));
        }
        if r.steps.len() > MAX_STEPS {
            return Err(Error::Other("too many steps".into()));
        }
        if let Some(bad) = r.steps.iter().find(|s| !check(s)) {
            return Err(Error::Other(format!("this step can't run here: {}", serde_json::to_string(bad).unwrap_or_default())));
        }
        let now = now_ms();
        r.updated_ms = now;
        match self.list.iter_mut().find(|x| !r.id.is_empty() && x.id == r.id) {
            Some(x) => {
                r.created_ms = x.created_ms;
                *x = r.clone();
            }
            None => {
                r.id = format!("r{now:x}");
                // Several saved in the same millisecond (restoring a backup) must not share an id.
                let mut n = 1;
                while self.list.iter().any(|x| x.id == r.id) {
                    n += 1;
                    r.id = format!("r{now:x}-{n}");
                }
                r.created_ms = now;
                self.list.push(r.clone());
            }
        }
        self.save()?;
        Ok(r)
    }

    pub fn delete(&mut self, id: &str) -> Result<()> {
        let n = self.list.len();
        self.list.retain(|r| r.id != id);
        if n == self.list.len() {
            return Err(Error::Other("no such recipe".into()));
        }
        self.save()
    }

    pub fn export(&self, id: &str) -> Result<String> {
        let r = self.get(id).ok_or_else(|| Error::Other("no such recipe".into()))?;
        let f = RecipeFile { format: RECIPE_FORMAT.into(), version: 1, name: r.name.clone(), description: r.description.clone(), steps: r.steps.clone() };
        serde_json::to_string_pretty(&f).map_err(|e| Error::Other(e.to_string()))
    }

    /// Imports a `.jgr` recipe. Steps this PC can't run (unknown apps, scripts that only
    /// existed on the other PC) are dropped and counted.
    pub fn import(&mut self, json: &str, check: &dyn Fn(&Step) -> bool) -> Result<(Recipe, usize)> {
        let f: RecipeFile = serde_json::from_str(json).map_err(|_| Error::Other("not a JG Reboots recipe".into()))?;
        if f.format != RECIPE_FORMAT {
            return Err(Error::Other("not a JG Reboots recipe".into()));
        }
        if f.version > 1 {
            return Err(Error::Other("made with a newer version".into()));
        }
        let total = f.steps.len();
        let steps: Vec<Step> = f.steps.into_iter().filter(|s| check(s)).collect();
        let dropped = total - steps.len();
        let r = self.upsert(Recipe { id: String::new(), name: f.name, description: f.description, steps, created_ms: 0, updated_ms: 0 }, check)?;
        Ok((r, dropped))
    }

    pub fn replace_all(&mut self, list: Vec<Recipe>) -> Result<()> {
        self.list = list;
        self.save()
    }
}

/// Peeks at a `.jgr` file: "jgr-profile" or "jgr-recipe".
pub fn file_kind(json: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(json).ok()?.get("format")?.as_str().map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(name: &str, steps: Vec<Step>) -> Recipe {
        Recipe { id: String::new(), name: name.into(), description: String::new(), steps, created_ms: 0, updated_ms: 0 }
    }

    #[test]
    fn crud_export_import() {
        let d = tempfile::tempdir().unwrap();
        let mut st = RecipeStore::open(d.path().join("recipes.json"));
        let ok = |_: &Step| true;
        let a = st.upsert(r("Gaming", vec![Step::App { id: "steam".into() }, Step::Reboot, Step::Script { id: "s1".into() }]), &ok).unwrap();
        assert!(st.upsert(r("", vec![Step::Reboot]), &ok).is_err());
        assert!(st.upsert(r("x", vec![]), &ok).is_err());
        let json = st.export(&a.id).unwrap();
        assert_eq!(file_kind(&json).as_deref(), Some(RECIPE_FORMAT));
        // The other PC doesn't have script s1.
        let (b, dropped) = st.import(&json, &|s| !matches!(s, Step::Script { .. })).unwrap();
        assert_eq!(dropped, 1);
        assert_eq!(b.steps, [Step::App { id: "steam".into() }, Step::Reboot]);
        assert_eq!(RecipeStore::open(d.path().join("recipes.json")).list().len(), 2);
        st.delete(&a.id).unwrap();
        assert!(st.import("{\"format\":\"jgr-profile\"}", &ok).is_err());
    }
}
