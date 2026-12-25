//! Work that needs administrator rights (machine-wide tweaks, restore points, scripts
//! marked "as administrator"). JG Reboots itself never runs elevated: it writes the work to
//! a job file and starts a second copy of itself with `--elevated <job> <result>` through
//! UAC, so the user sees one prompt per batch of admin work.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::{
    proc,
    registry::{Hive, RegValue, Registry},
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Op {
    #[serde(rename_all = "camelCase")]
    RegSet { hive: Hive, key: String, name: String, value: RegValue },
    /// Deletes a value, or the whole key when `name` is None.
    #[serde(rename_all = "camelCase")]
    RegDelete { hive: Hive, key: String, name: Option<String> },
    /// A program and its arguments (no shell).
    #[serde(rename_all = "camelCase")]
    Command { program: String, args: Vec<String> },
    /// A PowerShell snippet.
    #[serde(rename_all = "camelCase")]
    PowerShell { script: String },
    /// A PowerShell snippet that may take long (DISM, SFC): its own time limit.
    #[serde(rename_all = "camelCase")]
    PowerShellTimed { script: String, timeout_secs: u64 },
    /// A Windows restore point (needs System Protection on for C:).
    #[serde(rename_all = "camelCase")]
    RestorePoint { description: String },
    /// Enable or disable a scheduled task by its full path (`\Microsoft\Windows\...`). A task
    /// that isn't on this build is left alone. Admin, because these are system tasks.
    #[serde(rename_all = "camelCase")]
    ScheduledTask { path: String, enable: bool },
}

/// A scheduled-task path with nothing in it but what task paths are made of, so it is safe to
/// hand to schtasks.exe.
pub fn safe_task_path(path: &str) -> bool {
    path.starts_with('\\') && path.len() <= 260 && path.chars().all(|c| c.is_alphanumeric() || matches!(c, '\\' | ' ' | '_' | '-' | '.' | '(' | ')'))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Job {
    pub ops: Vec<Op>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpResult {
    pub ok: bool,
    pub message: String,
}

impl OpResult {
    fn ok(m: impl Into<String>) -> Self {
        OpResult { ok: true, message: m.into() }
    }
    fn err(m: impl Into<String>) -> Self {
        OpResult { ok: false, message: m.into() }
    }
}

/// Runs every op in this process, one result per op (an error never skips the rest).
pub fn execute(job: &Job, reg: &mut dyn Registry) -> Vec<OpResult> {
    job.ops.iter().map(|op| execute_op(op, reg)).collect()
}

fn execute_op(op: &Op, reg: &mut dyn Registry) -> OpResult {
    match op {
        Op::RegSet { hive, key, name, value } => match reg.set(*hive, key, name, value) {
            Ok(()) => OpResult::ok(format!("{hive:?}\\{key} {name} = {value}")),
            Err(e) => OpResult::err(format!("{hive:?}\\{key} {name}: {e}")),
        },
        Op::RegDelete { hive, key, name } => {
            let r = match name {
                Some(n) => reg.delete_value(*hive, key, n),
                None => reg.delete_key(*hive, key),
            };
            match r {
                Ok(()) => OpResult::ok(format!("deleted {hive:?}\\{key} {}", name.as_deref().unwrap_or("(key)"))),
                Err(e) => OpResult::err(format!("{hive:?}\\{key}: {e}")),
            }
        }
        Op::Command { program, args } => {
            let mut c = std::process::Command::new(program);
            c.args(args);
            proc::hide_window(&mut c);
            match c.output() {
                Ok(o) if o.status.success() => OpResult::ok(String::from_utf8_lossy(&o.stdout).trim().to_string()),
                Ok(o) => OpResult::err(format!(
                    "{program} exited with {}: {}{}",
                    o.status.code().unwrap_or(-1),
                    String::from_utf8_lossy(&o.stdout).trim(),
                    String::from_utf8_lossy(&o.stderr).trim()
                )),
                Err(e) => OpResult::err(format!("{program}: {e}")),
            }
        }
        Op::PowerShell { script } => run_ps(script, Duration::from_secs(600)),
        Op::PowerShellTimed { script, timeout_secs } => run_ps(script, Duration::from_secs((*timeout_secs).clamp(10, 4 * 3600))),
        Op::ScheduledTask { path, enable } => {
            if !safe_task_path(path) {
                return OpResult::err(format!("bad task path: {path}"));
            }
            let run = |args: &[&str]| {
                let mut c = std::process::Command::new("schtasks.exe");
                c.args(args);
                proc::hide_window(&mut c);
                c.output().map(|o| o.status.success()).unwrap_or(false)
            };
            // A task that isn't here (not on this build) is nothing to change.
            if !run(&["/Query", "/TN", path]) {
                return OpResult::ok(format!("task {path} not present"));
            }
            let flag = if *enable { "/ENABLE" } else { "/DISABLE" };
            if run(&["/Change", "/TN", path, flag]) {
                OpResult::ok(format!("task {path} {}", if *enable { "enabled" } else { "disabled" }))
            } else {
                OpResult::err(format!("task {path}: schtasks {flag} failed"))
            }
        }
        Op::RestorePoint { description } => {
            // Windows allows one restore point per 24 h by default; this key lifts that for us.
            let d = crate::programs::ps_quote(description);
            run_ps(
                &format!(
                    "Enable-ComputerRestore -Drive \"$env:SystemDrive\\\" -ErrorAction SilentlyContinue; \
                     New-ItemProperty -Path 'HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\SystemRestore' -Name SystemRestorePointCreationFrequency -Value 0 -PropertyType DWord -Force | Out-Null; \
                     Checkpoint-Computer -Description {d} -RestorePointType MODIFY_SETTINGS"
                ),
                Duration::from_secs(600),
            )
        }
    }
}

fn run_ps(script: &str, timeout: Duration) -> OpResult {
    let cancel = crate::queue::CancelToken::new();
    let c2 = cancel.clone();
    let t = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        while start.elapsed() < timeout && !c2.is_cancelled() {
            std::thread::sleep(Duration::from_millis(200));
        }
        c2.cancel();
    });
    let r = proc::run_streaming(proc::powershell_command(script), &cancel, &mut |_| {});
    cancel.cancel();
    let _ = t.join();
    match r {
        Ok((Some(0), out)) => OpResult::ok(out.trim().to_string()),
        Ok((Some(c), out)) => OpResult::err(format!("exit {c}: {}", out.trim())),
        Ok((None, _)) => OpResult::err("timed out"),
        Err(proc::RunError::NotFound) => OpResult::err("PowerShell is not available"),
        Err(proc::RunError::Io(e)) => OpResult::err(e),
    }
}

/// SHA-256 of a job file, in hex: the elevated copy only runs the exact job the app wrote,
/// even if another process swapped the file while the UAC prompt was open.
pub fn job_hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// How long to wait for an elevated job: an hour, or longer when it holds long operations.
pub fn job_timeout(job: &Job) -> Duration {
    let long: u64 = job.ops.iter().map(|op| if let Op::PowerShellTimed { timeout_secs, .. } = op { (*timeout_secs).clamp(10, 4 * 3600) } else { 0 }).sum();
    Duration::from_secs(3600.max(long + 600))
}

/// `--elevated <job> <result> <sha256>` entry point, called from main() before the window opens.
pub fn main_elevated(job_path: &Path, result_path: &Path, expected_hash: &str) -> i32 {
    let job = std::fs::read(job_path).map_err(|e| e.to_string()).and_then(|bytes| {
        if job_hash(&bytes) != expected_hash.to_ascii_lowercase() {
            return Err("the job file changed after it was written".to_string());
        }
        serde_json::from_slice::<Job>(&bytes).map_err(|e| e.to_string())
    });
    let results = match job {
        Ok(job) => execute(&job, &mut crate::registry::WinRegistry),
        Err(e) => vec![OpResult::err(format!("could not read the job: {e}"))],
    };
    let ok = results.iter().all(|r| r.ok);
    let _ = crate::fsutil::write_atomic(result_path, serde_json::to_string(&results).unwrap_or_default().as_bytes());
    if ok {
        0
    } else {
        1
    }
}

#[derive(Debug, PartialEq)]
pub enum ElevationError {
    /// The user said No to the UAC prompt.
    Declined,
    Failed(String),
}

/// The PowerShell that shows the UAC prompt and waits for the elevated copy.
fn elevation_script(exe: &Path, job_path: &Path, result_path: &Path, hash: &str) -> String {
    let q = |s: String| crate::programs::ps_quote(&s);
    format!(
        "try {{ $p = Start-Process -FilePath {} -ArgumentList @('--elevated', {}, {}, '{hash}') -Verb RunAs -Wait -PassThru -WindowStyle Hidden; Write-Output (ConvertTo-Json @{{ code = $p.ExitCode }} -Compress) }} \
         catch {{ Write-Output (ConvertTo-Json @{{ code = -1; declined = $true; message = \"$_\" }} -Compress) }}",
        q(exe.display().to_string()),
        q(format!("\"{}\"", job_path.display())),
        q(format!("\"{}\"", result_path.display()))
    )
}

/// Runs `job` as administrator: one UAC prompt, waits for it to finish.
pub fn run_elevated(exe: &Path, job: &Job, work_dir: &Path) -> Result<Vec<OpResult>, ElevationError> {
    if job.ops.is_empty() {
        return Ok(Vec::new());
    }
    std::fs::create_dir_all(work_dir).map_err(|e| ElevationError::Failed(e.to_string()))?;
    let stamp = crate::queue::now_ms();
    let job_path: PathBuf = work_dir.join(format!("elevated-{stamp}.json"));
    let result_path: PathBuf = work_dir.join(format!("elevated-{stamp}.result.json"));
    let bytes = serde_json::to_vec(job).unwrap_or_default();
    crate::fsutil::write_atomic(&job_path, &bytes).map_err(|e| ElevationError::Failed(e.to_string()))?;
    let hash = job_hash(&bytes);
    let script = elevation_script(exe, &job_path, &result_path, &hash);
    let out = proc::powershell_json(&script, job_timeout(job)).map_err(ElevationError::Failed);
    let _ = std::fs::remove_file(&job_path);
    let v = out?;
    if v.get("declined").and_then(|d| d.as_bool()) == Some(true) {
        return Err(ElevationError::Declined);
    }
    let results = std::fs::read_to_string(&result_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<OpResult>>(&s).ok())
        .ok_or_else(|| ElevationError::Failed(format!("no result (exit code {})", v.get("code").cloned().unwrap_or_default())));
    let _ = std::fs::remove_file(&result_path);
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::MemRegistry;

    #[test]
    fn job_round_trips_and_runs_registry_ops() {
        let job = Job {
            ops: vec![
                Op::RegSet { hive: Hive::LocalMachine, key: r"SYSTEM\X".into(), name: "LongPathsEnabled".into(), value: RegValue::Dword(1) },
                Op::RegDelete { hive: Hive::LocalMachine, key: r"SYSTEM\Y".into(), name: Some("Gone".into()) },
            ],
        };
        let json = serde_json::to_string(&job).unwrap();
        assert!(json.contains("\"op\":\"regSet\"") && json.contains("\"hive\":\"HKLM\""));
        let back: Job = serde_json::from_str(&json).unwrap();
        let mut r = MemRegistry::default();
        let res = execute(&back, &mut r);
        assert!(res.iter().all(|x| x.ok), "{res:?}");
        assert_eq!(r.get(Hive::LocalMachine, r"SYSTEM\X", "LongPathsEnabled"), Some(RegValue::Dword(1)));
    }

    #[cfg(unix)]
    #[test]
    fn commands_report_failures() {
        let mut r = MemRegistry::default();
        let res = execute(&Job { ops: vec![Op::Command { program: "false".into(), args: vec![] }, Op::Command { program: "true".into(), args: vec![] }] }, &mut r);
        assert!(!res[0].ok);
        assert!(res[1].ok);
    }

    #[test]
    fn task_paths_are_checked() {
        assert!(safe_task_path(r"\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser"));
        assert!(safe_task_path(r"\Microsoft\Windows\Feedback\Siuf\DmClient"));
        assert!(!safe_task_path(r"Microsoft\Windows\x")); // must be rooted
        assert!(!safe_task_path("\\x & calc.exe"));
        assert!(!safe_task_path("\\x\"y"));
    }

    #[test]
    fn main_elevated_writes_results() {
        let d = tempfile::tempdir().unwrap();
        let job = d.path().join("j.json");
        let res = d.path().join("r.json");
        std::fs::write(&job, "not json").unwrap();
        assert_eq!(main_elevated(&job, &res, &job_hash(b"not json")), 1);
        let r: Vec<OpResult> = serde_json::from_str(&std::fs::read_to_string(&res).unwrap()).unwrap();
        assert!(!r[0].ok);
        // A job swapped after it was written is refused, whatever it holds.
        std::fs::write(&job, r#"{"ops":[]}"#).unwrap();
        assert_eq!(main_elevated(&job, &res, &job_hash(b"{\"ops\":[{}]}")), 1);
        let r: Vec<OpResult> = serde_json::from_str(&std::fs::read_to_string(&res).unwrap()).unwrap();
        assert!(r[0].message.contains("changed"));
        assert_eq!(main_elevated(&job, &res, &job_hash(br#"{"ops":[]}"#)), 0);
        let long = Job { ops: vec![Op::PowerShellTimed { script: String::new(), timeout_secs: 14_400 }] };
        assert!(job_timeout(&long) > Duration::from_secs(14_400));
        assert_eq!(job_timeout(&Job::default()), Duration::from_secs(3600));
    }

    /// PowerShell also ends a single-quoted string at a typographic quote: a folder called
    /// "Joe’s tools" left every administrator step unable to start.
    #[test]
    fn a_folder_with_a_typographic_quote_can_ask_for_permission() {
        let odd = Path::new("C:\\Joe\u{2019}s tools\\jgreboots.exe");
        let s = elevation_script(odd, Path::new("C:\\j\u{2019}b.json"), Path::new("C:\\r\u{2019}s.json"), "abc");
        for p in ["Joe\u{2019}\u{2019}s", "j\u{2019}\u{2019}b", "r\u{2019}\u{2019}s"] {
            assert!(s.contains(p), "{p} in {s}");
        }
    }
}
