//! The Windows registry behind a small trait, so tweak logic can be tested anywhere.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Hive {
    #[serde(rename = "HKCU")]
    CurrentUser,
    #[serde(rename = "HKLM")]
    LocalMachine,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RegValue {
    Dword(u32),
    String(String),
}

impl std::fmt::Display for RegValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RegValue::Dword(d) => write!(f, "{d}"),
            RegValue::String(s) => write!(f, "\"{s}\""),
        }
    }
}

pub trait Registry {
    /// `name` "" is the key's default value.
    fn get(&self, hive: Hive, key: &str, name: &str) -> Option<RegValue>;
    fn key_exists(&self, hive: Hive, key: &str) -> bool;
    fn set(&mut self, hive: Hive, key: &str, name: &str, value: &RegValue) -> Result<(), String>;
    fn delete_value(&mut self, hive: Hive, key: &str, name: &str) -> Result<(), String>;
    fn delete_key(&mut self, hive: Hive, key: &str) -> Result<(), String>;
}

/// An in-memory registry for tests.
#[derive(Default, Debug)]
pub struct MemRegistry {
    pub values: BTreeMap<(Hive, String, String), RegValue>,
    pub keys: std::collections::BTreeSet<(Hive, String)>,
}

impl Registry for MemRegistry {
    fn get(&self, hive: Hive, key: &str, name: &str) -> Option<RegValue> {
        self.values.get(&(hive, key.to_ascii_lowercase(), name.to_ascii_lowercase())).cloned()
    }
    fn key_exists(&self, hive: Hive, key: &str) -> bool {
        let k = key.to_ascii_lowercase();
        self.keys.iter().any(|(h, x)| *h == hive && (*x == k || x.starts_with(&format!("{k}\\"))))
    }
    fn set(&mut self, hive: Hive, key: &str, name: &str, value: &RegValue) -> Result<(), String> {
        self.keys.insert((hive, key.to_ascii_lowercase()));
        self.values.insert((hive, key.to_ascii_lowercase(), name.to_ascii_lowercase()), value.clone());
        Ok(())
    }
    fn delete_value(&mut self, hive: Hive, key: &str, name: &str) -> Result<(), String> {
        self.values.remove(&(hive, key.to_ascii_lowercase(), name.to_ascii_lowercase()));
        Ok(())
    }
    fn delete_key(&mut self, hive: Hive, key: &str) -> Result<(), String> {
        let k = key.to_ascii_lowercase();
        let pre = format!("{k}\\");
        self.keys.retain(|(h, x)| !(*h == hive && (*x == k || x.starts_with(&pre))));
        self.values.retain(|(h, x, _), _| !(*h == hive && (*x == k || x.starts_with(&pre))));
        Ok(())
    }
}

/// The real registry (Windows only).
pub struct WinRegistry;

#[cfg(windows)]
mod win {
    use super::*;
    use winreg::{
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE},
        RegKey,
    };

    fn root(h: Hive) -> RegKey {
        RegKey::predef(match h {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        })
    }

    impl Registry for WinRegistry {
        fn get(&self, hive: Hive, key: &str, name: &str) -> Option<RegValue> {
            let k = root(hive).open_subkey_with_flags(key, KEY_READ).ok()?;
            if let Ok(d) = k.get_value::<u32, _>(name) {
                return Some(RegValue::Dword(d));
            }
            k.get_value::<String, _>(name).ok().map(RegValue::String)
        }
        fn key_exists(&self, hive: Hive, key: &str) -> bool {
            root(hive).open_subkey_with_flags(key, KEY_READ).is_ok()
        }
        fn set(&mut self, hive: Hive, key: &str, name: &str, value: &RegValue) -> Result<(), String> {
            let (k, _) = root(hive).create_subkey_with_flags(key, KEY_WRITE).map_err(|e| e.to_string())?;
            match value {
                RegValue::Dword(d) => k.set_value(name, d),
                RegValue::String(s) => k.set_value(name, s),
            }
            .map_err(|e| e.to_string())
        }
        fn delete_value(&mut self, hive: Hive, key: &str, name: &str) -> Result<(), String> {
            match root(hive).open_subkey_with_flags(key, KEY_WRITE) {
                Ok(k) => match k.delete_value(name) {
                    Ok(()) => Ok(()),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    Err(e) => Err(e.to_string()),
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e.to_string()),
            }
        }
        fn delete_key(&mut self, hive: Hive, key: &str) -> Result<(), String> {
            match root(hive).delete_subkey_all(key) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e.to_string()),
            }
        }
    }
}

#[cfg(not(windows))]
impl Registry for WinRegistry {
    fn get(&self, _: Hive, _: &str, _: &str) -> Option<RegValue> {
        None
    }
    fn key_exists(&self, _: Hive, _: &str) -> bool {
        false
    }
    fn set(&mut self, _: Hive, _: &str, _: &str, _: &RegValue) -> Result<(), String> {
        Err("the registry needs Windows".into())
    }
    fn delete_value(&mut self, _: Hive, _: &str, _: &str) -> Result<(), String> {
        Err("the registry needs Windows".into())
    }
    fn delete_key(&mut self, _: Hive, _: &str) -> Result<(), String> {
        Err("the registry needs Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mem_registry_is_case_insensitive_and_deletes_trees() {
        let mut r = MemRegistry::default();
        r.set(Hive::CurrentUser, r"Software\A\B", "X", &RegValue::Dword(1)).unwrap();
        assert_eq!(r.get(Hive::CurrentUser, r"software\a\b", "x"), Some(RegValue::Dword(1)));
        assert!(r.key_exists(Hive::CurrentUser, r"Software\A"));
        r.delete_key(Hive::CurrentUser, r"Software\A").unwrap();
        assert!(r.get(Hive::CurrentUser, r"Software\A\B", "X").is_none());
        assert!(!r.key_exists(Hive::CurrentUser, r"Software\A\B"));
    }

    #[test]
    fn values_serialize_plainly() {
        assert_eq!(serde_json::to_string(&RegValue::Dword(0)).unwrap(), "0");
        assert_eq!(serde_json::from_str::<RegValue>("\"1\"").unwrap(), RegValue::String("1".into()));
        assert_eq!(serde_json::to_string(&Hive::LocalMachine).unwrap(), "\"HKLM\"");
    }
}
