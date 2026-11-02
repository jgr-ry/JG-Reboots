//! Running other programs: hidden windows, output streamed as it arrives, cancellable,
//! and PowerShell scripts that answer in JSON.

use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use base64::Engine;

use crate::queue::CancelToken;

pub enum RunError {
    NotFound,
    Io(String),
}

/// Runs a command, passing its output (stdout and stderr) to `on_chunk` as it arrives.
/// Returns the exit code (`None` if it was cancelled and killed) and the whole output.
pub fn run_streaming(mut cmd: Command, cancel: &CancelToken, on_chunk: &mut dyn FnMut(&str)) -> Result<(Option<i32>, String), RunError> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    hide_window(&mut cmd);
    let mut child: Child = cmd.spawn().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { RunError::NotFound } else { RunError::Io(e.to_string()) })?;

    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let mut readers = Vec::new();
    for pipe in [child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>), child.stderr.take().map(|p| Box::new(p) as _)].into_iter().flatten() {
        let tx = tx.clone();
        readers.push(thread::spawn(move || {
            let mut pipe = pipe;
            let mut buf = [0u8; 4096];
            while let Ok(n) = pipe.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        }));
    }
    drop(tx);

    let mut all = Vec::new();
    let mut killed_at: Option<Instant> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(bytes) => {
                on_chunk(&String::from_utf8_lossy(&bytes));
                all.extend_from_slice(&bytes);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            // Both pipes closed: the process is finishing.
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if cancel.is_cancelled() && killed_at.is_none() {
            killed_at = Some(Instant::now());
            // The whole tree: DISM or SFC started by PowerShell would otherwise keep running
            // (and keep our pipes open).
            kill_tree(child.id());
            let _ = child.kill();
        }
        // A grandchild that survived still holds the pipes: stop waiting for them.
        if killed_at.is_some_and(|t| t.elapsed() > Duration::from_secs(5)) {
            break;
        }
    }
    if killed_at.is_none() {
        for r in readers {
            let _ = r.join();
        }
    }
    let cancelled = killed_at.is_some();
    let status = child.wait().map_err(|e| RunError::Io(e.to_string()))?;
    let text = String::from_utf8_lossy(&all).into_owned();
    Ok((if cancelled { None } else { Some(status.code().unwrap_or(-1)) }, text))
}

/// Ends a process and everything it started.
#[cfg(windows)]
fn kill_tree(pid: u32) {
    let mut c = Command::new("taskkill.exe");
    c.args(["/PID", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    hide_window(&mut c);
    let _ = c.status();
}

#[cfg(not(windows))]
fn kill_tree(_: u32) {}

#[cfg(windows)]
pub fn hide_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub fn hide_window(_: &mut Command) {}

/// `-EncodedCommand` takes the script as UTF-16LE in base64: no quoting problems at all.
pub fn encode_powershell(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Lines put before every script: UTF-8 output, no progress bars, stop on errors.
const PS_PRELUDE: &str = "$ProgressPreference='SilentlyContinue';$ErrorActionPreference='Stop';[Console]::OutputEncoding=[Text.Encoding]::UTF8;";

/// The command that runs `script` in Windows PowerShell 5.1 (always present on Windows 10/11).
///
/// A command line holds at most 32 767 characters, so a long script (the health check) doesn't
/// go in `-EncodedCommand`: it travels in environment variables of the child process (each
/// under that limit, never on disk where another process could swap it) and a short
/// bootstrap joins and runs it.
pub fn powershell_command(script: &str) -> Command {
    let full = format!("{PS_PRELUDE}{script}");
    let mut c = Command::new("powershell.exe");
    c.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand"]);
    let encoded = encode_powershell(&full);
    if encoded.len() <= MAX_ENCODED {
        c.arg(encoded);
        return c;
    }
    let chars: Vec<char> = full.chars().collect();
    let chunks: Vec<String> = chars.chunks(ENV_CHUNK).map(|ch| ch.iter().collect()).collect();
    for (i, ch) in chunks.iter().enumerate() {
        c.env(format!("JGR_PS_{i}"), ch);
    }
    c.arg(encode_powershell(&long_script_bootstrap(chunks.len())));
    c
}

/// Room for `-EncodedCommand` and the rest of the command line.
const MAX_ENCODED: usize = 30_000;
const ENV_CHUNK: usize = 30_000;

fn long_script_bootstrap(chunks: usize) -> String {
    let last = chunks.saturating_sub(1);
    format!(
        "{PS_PRELUDE}$s = -join (0..{last} | ForEach-Object {{ [Environment]::GetEnvironmentVariable(\"JGR_PS_$_\") }}); 0..{last} | ForEach-Object {{ [Environment]::SetEnvironmentVariable(\"JGR_PS_$_\", $null) }}; . ([scriptblock]::Create($s))"
    )
}

/// Runs a PowerShell script that prints one JSON document (`... | ConvertTo-Json -Compress`).
pub fn powershell_json(script: &str, timeout: Duration) -> Result<serde_json::Value, String> {
    let cancel = CancelToken::new();
    let c2 = cancel.clone();
    let started = Instant::now();
    let watchdog = thread::spawn(move || {
        while started.elapsed() < timeout && !c2.is_cancelled() {
            thread::sleep(Duration::from_millis(100));
        }
        c2.cancel();
    });
    let r = run_streaming(powershell_command(script), &cancel, &mut |_| {});
    let timed_out = cancel.is_cancelled();
    cancel.cancel();
    let _ = watchdog.join();
    match r {
        Ok((Some(0), out)) => parse_json_output(&out),
        Ok((Some(c), out)) => Err(format!("PowerShell exited with {c}: {}", out.trim())),
        Ok((None, _)) if timed_out => Err("PowerShell timed out".into()),
        Ok((None, _)) => Err("cancelled".into()),
        Err(RunError::NotFound) => Err("PowerShell is not available".into()),
        Err(RunError::Io(e)) => Err(e),
    }
}

/// Runs a PowerShell script to the end (or until `timeout` or `cancel`): its exit code and
/// everything it printed.
pub fn powershell_output(script: &str, timeout: Duration, cancel: &CancelToken) -> Result<(i32, String), String> {
    let own = CancelToken::new();
    let (c2, parent) = (own.clone(), cancel.clone());
    let started = Instant::now();
    let watchdog = thread::spawn(move || {
        while started.elapsed() < timeout && !c2.is_cancelled() && !parent.is_cancelled() {
            thread::sleep(Duration::from_millis(150));
        }
        c2.cancel();
    });
    let r = run_streaming(powershell_command(script), &own, &mut |_| {});
    let stopped = own.is_cancelled();
    own.cancel();
    let _ = watchdog.join();
    match r {
        Ok((Some(c), out)) => Ok((c, out)),
        Ok((None, _)) if cancel.is_cancelled() => Err("cancelled".into()),
        Ok((None, _)) if stopped => Err("timed out".into()),
        Ok((None, out)) => Err(out),
        Err(RunError::NotFound) => Err("PowerShell is not available".into()),
        Err(RunError::Io(e)) => Err(e),
    }
}

/// The JSON in a script's output: the last line that parses (PowerShell sometimes prints
/// warnings first).
pub fn parse_json_output(out: &str) -> Result<serde_json::Value, String> {
    let t = out.trim().trim_start_matches('\u{feff}');
    if let Ok(v) = serde_json::from_str(t) {
        return Ok(v);
    }
    for l in t.lines().rev() {
        if let Ok(v) = serde_json::from_str(l.trim()) {
            return Ok(v);
        }
    }
    Err(format!("unexpected PowerShell output: {}", t.chars().take(300).collect::<String>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_scripts_travel_in_the_environment() {
        let short = powershell_command("'hi'");
        assert_eq!(short.get_envs().count(), 0);
        let long = "x".repeat(70_000);
        let c = powershell_command(&long);
        let envs: Vec<_> = c.get_envs().collect();
        assert_eq!(envs.len(), 3);
        let joined: String = (0..3).map(|i| c.get_envs().find(|(k, _)| *k == format!("JGR_PS_{i}").as_str()).unwrap().1.unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(joined, format!("{PS_PRELUDE}{long}"));
        let arg = c.get_args().last().unwrap().to_string_lossy().into_owned();
        assert!(arg.len() < 2000);
        assert!(long_script_bootstrap(3).contains("0..2"));
        // The health check is that long.
        assert!(encode_powershell(crate::health::USER_SCRIPT).len() > MAX_ENCODED);
    }

    #[test]
    fn encodes_utf16le() {
        // "a" → 0x61 0x00 → "YQA="
        assert_eq!(encode_powershell("a"), "YQA=");
        assert_eq!(encode_powershell("ñ"), "8QA=");
    }

    #[test]
    fn json_after_warnings() {
        assert_eq!(parse_json_output("WARNING: x\n{\"a\":1}\n").unwrap()["a"], 1);
        assert_eq!(parse_json_output("[1,2]").unwrap()[1], 2);
        assert!(parse_json_output("nope").is_err());
    }
}
