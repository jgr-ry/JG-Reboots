//! The user's own scripts (PowerShell or CMD), run as steps of a batch or a recipe.

use std::{path::PathBuf, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{
    install::{InstallEvent, InstallOutcome, Outcome, Phase},
    proc,
    queue::{now_ms, CancelToken},
    winget::ErrorKind,
    Error, Result,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shell {
    PowerShell,
    Cmd,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Script {
    pub id: String,
    pub name: String,
    pub shell: Shell,
    pub body: String,
    /// Run as administrator (one UAC prompt).
    #[serde(default)]
    pub admin: bool,
    /// Stop it after this many seconds (0 = no limit).
    #[serde(default)]
    pub timeout_secs: u64,
    pub created_ms: u64,
    pub updated_ms: u64,
}

#[derive(Serialize, Deserialize)]
struct StoreFile {
    version: u32,
    scripts: Vec<Script>,
}

pub const MAX_BODY: usize = 256 * 1024;

pub struct ScriptStore {
    path: PathBuf,
    list: Vec<Script>,
}

impl ScriptStore {
    pub fn open(path: PathBuf) -> Self {
        let list = match std::fs::read_to_string(&path) {
            Ok(s) => match serde_json::from_str::<StoreFile>(&s) {
                Ok(f) => f.scripts,
                Err(_) => {
                    let _ = crate::fsutil::quarantine(&path);
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        };
        ScriptStore { path, list }
    }

    pub fn list(&self) -> &[Script] {
        &self.list
    }

    fn save(&self) -> Result<()> {
        let json = serde_json::to_vec_pretty(&StoreFile { version: 1, scripts: self.list.clone() }).map_err(|e| Error::Other(e.to_string()))?;
        crate::fsutil::write_atomic(&self.path, &json)?;
        Ok(())
    }

    /// Creates or updates a script.
    pub fn upsert(&mut self, mut s: Script) -> Result<Script> {
        s.name = s.name.trim().chars().filter(|c| !c.is_control()).take(80).collect();
        if s.name.is_empty() {
            return Err(Error::Other("the script needs a name".into()));
        }
        if s.body.trim().is_empty() {
            return Err(Error::Other("the script is empty".into()));
        }
        if s.body.len() > MAX_BODY {
            return Err(Error::Other("the script is too long".into()));
        }
        let now = now_ms();
        s.updated_ms = now;
        match self.list.iter_mut().find(|x| x.id == s.id && !s.id.is_empty()) {
            Some(x) => {
                s.created_ms = x.created_ms;
                *x = s.clone();
            }
            None => {
                s.id = format!("s{now:x}");
                // Several saved in the same millisecond (restoring a backup) must not share an id.
                let mut n = 1;
                while self.list.iter().any(|x| x.id == s.id) {
                    n += 1;
                    s.id = format!("s{now:x}-{n}");
                }
                s.created_ms = now;
                self.list.push(s.clone());
            }
        }
        self.save()?;
        Ok(s)
    }

    pub fn delete(&mut self, id: &str) -> Result<()> {
        let n = self.list.len();
        self.list.retain(|s| s.id != id);
        if n == self.list.len() {
            return Err(Error::Other("no such script".into()));
        }
        self.save()
    }

    /// Replaces the whole list (restoring a backup), keeping ids.
    pub fn replace_all(&mut self, list: Vec<Script>) -> Result<()> {
        self.list = list;
        self.save()
    }
}

/// The file a script is written to before running, and how to run it.
pub fn file_and_command(s: &Script, dir: &std::path::Path) -> (PathBuf, String, Vec<String>) {
    match s.shell {
        Shell::PowerShell => {
            let p = dir.join(format!("{}.ps1", s.id));
            let args = vec!["-NoLogo".into(), "-NoProfile".into(), "-NonInteractive".into(), "-ExecutionPolicy".into(), "Bypass".into(), "-File".into(), p.display().to_string()];
            (p, "powershell.exe".into(), args)
        }
        Shell::Cmd => {
            let p = dir.join(format!("{}.cmd", s.id));
            let args = vec!["/d".into(), "/c".into(), p.display().to_string()];
            (p, "cmd.exe".into(), args)
        }
    }
}

/// What goes into the file: PowerShell gets a UTF-8 BOM (so 5.1 reads accents right),
/// CMD gets CRLF line ends and UTF-8 code page.
pub fn file_contents(s: &Script) -> Vec<u8> {
    match s.shell {
        Shell::PowerShell => {
            let mut v = vec![0xEF, 0xBB, 0xBF];
            v.extend_from_slice(s.body.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes());
            v
        }
        Shell::Cmd => format!("@chcp 65001 >nul\r\n{}", s.body.replace("\r\n", "\n").replace('\n', "\r\n")).into_bytes(),
    }
}

/// Runs a script in this process's rights (admin scripts go through the elevated job).
pub fn run(s: &Script, dir: &std::path::Path, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome {
    events(InstallEvent::Phase(Phase::Installing));
    events(InstallEvent::Progress(None));
    let (path, program, args) = file_and_command(s, dir);
    let command = format!("{program} {}", args.join(" "));
    if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&path, file_contents(s))) {
        return InstallOutcome { outcome: Outcome::Failed(ErrorKind::Unknown), code: None, installer_code: None, command, output: e.to_string() };
    }
    let mut cmd = std::process::Command::new(&program);
    cmd.args(&args);
    // A timeout is a cancel that only this script sees.
    let local = CancelToken::new();
    let (l2, outer) = (local.clone(), cancel.clone());
    let limit = (s.timeout_secs > 0).then(|| Duration::from_secs(s.timeout_secs));
    let started = std::time::Instant::now();
    let watcher = std::thread::spawn(move || loop {
        if outer.is_cancelled() || limit.is_some_and(|l| started.elapsed() > l) {
            l2.cancel();
        }
        if l2.is_cancelled() {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    });
    let r = proc::run_streaming(cmd, &local, &mut |_| {});
    local.cancel();
    let _ = watcher.join();
    let _ = std::fs::remove_file(&path);
    match r {
        Ok((Some(0), out)) => InstallOutcome { outcome: Outcome::Installed, code: None, installer_code: Some(0), command, output: out },
        Ok((Some(c), out)) => InstallOutcome { outcome: Outcome::Failed(ErrorKind::InstallerFailed), code: None, installer_code: Some(c as i64), command, output: out },
        Ok((None, out)) if cancel.is_cancelled() => InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command, output: out },
        Ok((None, out)) => InstallOutcome { outcome: Outcome::Failed(ErrorKind::Unknown), code: None, installer_code: None, command, output: format!("{out}\n(timed out)") },
        Err(_) => InstallOutcome { outcome: Outcome::Failed(ErrorKind::Unknown), code: None, installer_code: None, command, output: format!("{program} could not be started") },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(shell: Shell, body: &str) -> Script {
        Script { id: String::new(), name: "Test".into(), shell, body: body.into(), admin: false, timeout_secs: 0, created_ms: 0, updated_ms: 0 }
    }

    #[test]
    fn store_crud() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("scripts.json");
        let mut st = ScriptStore::open(p.clone());
        let s = st.upsert(script(Shell::PowerShell, "Write-Host hola")).unwrap();
        assert!(!s.id.is_empty());
        let mut s2 = s.clone();
        s2.body = "Write-Host adiós".into();
        st.upsert(s2).unwrap();
        let st2 = ScriptStore::open(p);
        assert_eq!(st2.list().len(), 1);
        assert_eq!(st2.list()[0].body, "Write-Host adiós");
        assert!(st.upsert(script(Shell::Cmd, "  ")).is_err());
        st.delete(&s.id).unwrap();
        assert!(st.delete(&s.id).is_err());
    }

    #[test]
    fn files_get_bom_and_crlf() {
        let ps = file_contents(&script(Shell::PowerShell, "a\nb"));
        assert_eq!(&ps[..3], &[0xEF, 0xBB, 0xBF]);
        assert!(String::from_utf8_lossy(&ps).contains("a\r\nb"));
        let c = String::from_utf8(file_contents(&script(Shell::Cmd, "echo hi"))).unwrap();
        assert!(c.starts_with("@chcp 65001 >nul\r\n"));
    }
}
