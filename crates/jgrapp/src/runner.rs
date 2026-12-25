//! Runs each kind of step on this PC: apps (from the cache or winget), downloads into the
//! cache, tweaks, Store app removal, scripts and config restores.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use jgrcore::{
    backup,
    cache::{self, Cache, CacheEntry},
    catalog::{Catalog, Source},
    elevated::{self, ElevationError, Job, Op},
    install::{self, InstallEvent, InstallOutcome, Installer, Outcome, Phase, SystemInstaller},
    maintenance::MaintenanceCatalog,
    proc,
    programs::{self, BloatCatalog},
    queue::CancelToken,
    registry::{Registry, WinRegistry},
    scripts::{self, Script},
    steps::{Step, StepRunner, Task},
    tweaks::{self, TweakCatalog, TweakStore},
    winget::{self, ErrorKind},
};
use parking_lot::Mutex;

use crate::settings;

pub struct SystemRunner {
    pub catalog: Arc<Catalog>,
    pub tweaks: Arc<TweakCatalog>,
    pub bloat: Arc<BloatCatalog>,
    pub maintenance: Arc<MaintenanceCatalog>,
    pub scripts: Vec<Script>,
    pub tweak_store: Arc<Mutex<TweakStore>>,
    pub cache: Arc<Mutex<Cache>>,
    pub use_cache: bool,
    pub restore_point: bool,
    /// One restore point per batch is enough.
    pub restore_point_done: AtomicBool,
    pub installer: SystemInstaller,
    pub winget: PathBuf,
}

fn ok(command: String, output: String) -> InstallOutcome {
    InstallOutcome { outcome: Outcome::Installed, code: None, installer_code: None, command, output }
}

fn failed(kind: ErrorKind, command: String, output: String) -> InstallOutcome {
    InstallOutcome { outcome: Outcome::Failed(kind), code: None, installer_code: None, command, output }
}

/// OneDrive removal, administrator part: block it from coming back (policy + the Default
/// profile's Run value), drop its scheduled tasks and the Explorer sidebar entry for everyone,
/// and uninstall a per-machine install if there is one. The per-user uninstall is the user
/// script below — it can't run here (a per-user package refuses to uninstall elevated).
const ONEDRIVE_MACHINE: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
taskkill /f /im OneDrive.exe | Out-Null
taskkill /f /im FileCoAuth.exe | Out-Null
New-Item -Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OneDrive' -Force | Out-Null
Set-ItemProperty -Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OneDrive' -Name 'DisableFileSyncNGSC' -Type DWord -Value 1
# Stop Windows reinstalling OneDrive for accounts created later (the Run value in the Default profile).
reg load 'HKU\JgrDefault' "$env:SystemDrive\Users\Default\NTUSER.DAT" | Out-Null
reg delete 'HKU\JgrDefault\Software\Microsoft\Windows\CurrentVersion\Run' /v OneDriveSetup /f | Out-Null
[gc]::Collect(); Start-Sleep -Milliseconds 200; reg unload 'HKU\JgrDefault' | Out-Null
Get-ScheduledTask -TaskName 'OneDrive*' -ErrorAction SilentlyContinue | Unregister-ScheduledTask -Confirm:$false -ErrorAction SilentlyContinue
foreach ($c in @('HKLM:\SOFTWARE\Classes\CLSID\{018D5C66-4533-4307-9B53-224DE2ED1FE6}', 'HKLM:\SOFTWARE\Classes\Wow6432Node\CLSID\{018D5C66-4533-4307-9B53-224DE2ED1FE6}')) {
  if (Test-Path -LiteralPath $c) { Set-ItemProperty -LiteralPath $c -Name 'System.IsPinnedToNameSpaceTree' -Type DWord -Value 0 }
}
if (Get-Service -Name OneSyncSvc -ErrorAction SilentlyContinue) { Set-Service -Name OneSyncSvc -StartupType Disabled -ErrorAction SilentlyContinue }
# A per-machine install (rare): uninstall it. Never on a normal per-user setup.
if (Get-ItemProperty -Path 'HKLM:\SOFTWARE\Microsoft\OneDrive' -Name 'Version' -ErrorAction SilentlyContinue) {
  foreach ($s in @("$env:ProgramFiles\Microsoft OneDrive\OneDriveSetup.exe", "${env:ProgramFiles(x86)}\Microsoft OneDrive\OneDriveSetup.exe")) {
    if (Test-Path -LiteralPath $s) { Start-Process -FilePath $s -ArgumentList '/uninstall' -Wait }
  }
}
Remove-Item -LiteralPath "$env:ProgramData\Microsoft OneDrive" -Recurse -Force -ErrorAction SilentlyContinue
'machine ok'"#;

/// OneDrive removal, user part (unelevated, the real user's session): bring the folders OneDrive
/// redirected (Desktop/Documents/…) back into the profile so nothing looks lost, then uninstall
/// with winget (the stub as a fallback), hide the sidebar entry in both CLSID views, clear the
/// Run value and cache, and remove the empty OneDrive folder. Files are COPIED, not moved, and
/// the OneDrive folder is kept when it isn't empty, so data is never at risk.
const ONEDRIVE_USER: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
$usf = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders'
$sf  = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders'
$folders = @(
  @{ n = 'Desktop'; leaf = 'Desktop' },
  @{ n = 'Personal'; leaf = 'Documents' },
  @{ n = 'My Pictures'; leaf = 'Pictures' },
  @{ n = 'My Music'; leaf = 'Music' },
  @{ n = 'My Video'; leaf = 'Videos' },
  @{ n = '{374DE290-123F-4565-9164-39C4925E467B}'; leaf = 'Downloads' }
)
$moved = $false
foreach ($f in $folders) {
  $cur = (Get-ItemProperty -LiteralPath $usf -Name $f.n -ErrorAction SilentlyContinue).($f.n)
  if (-not $cur) { continue }
  $curEx = [Environment]::ExpandEnvironmentVariables($cur)
  if ($curEx -like '*\OneDrive\*' -or $curEx -like '*\OneDrive') {
    $target = Join-Path $env:UserProfile $f.leaf
    New-Item -ItemType Directory -Path $target -Force | Out-Null
    if ((Test-Path -LiteralPath $curEx) -and ($curEx -ne $target)) {
      robocopy $curEx $target /E /XO /XJ /R:1 /W:1 /NFL /NDL /NJH /NJS /NP | Out-Null
      $moved = $true
    }
    Set-ItemProperty -LiteralPath $usf -Name $f.n -Value "%USERPROFILE%\$($f.leaf)" -Type ExpandString
    Set-ItemProperty -LiteralPath $sf -Name $f.n -Value $target -Type String
  }
}
if ($moved) { Write-Output 'MOVED_FILES' }
taskkill /f /im OneDrive.exe | Out-Null
taskkill /f /im FileCoAuth.exe | Out-Null
$done = $false
if (Get-Command winget -ErrorAction SilentlyContinue) {
  winget uninstall --accept-source-agreements --disable-interactivity --id Microsoft.OneDrive | Out-Null
  if ($LASTEXITCODE -eq 0) { $done = $true }
}
if (-not $done) {
  foreach ($s in @("$env:LocalAppData\Microsoft\OneDrive\OneDriveSetup.exe", "$env:LocalAppData\Microsoft\OneDrive\Update\OneDriveSetup.exe", "$env:SystemRoot\System32\OneDriveSetup.exe")) {
    if (Test-Path -LiteralPath $s) { Start-Process -FilePath $s -ArgumentList '/uninstall' -Wait; break }
  }
}
foreach ($c in @('HKCU:\Software\Classes\CLSID\{018D5C66-4533-4307-9B53-224DE2ED1FE6}', 'HKCU:\Software\Classes\Wow6432Node\CLSID\{018D5C66-4533-4307-9B53-224DE2ED1FE6}')) {
  New-Item -Path $c -Force | Out-Null
  Set-ItemProperty -LiteralPath $c -Name 'System.IsPinnedToNameSpaceTree' -Type DWord -Value 0
}
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'OneDrive' -ErrorAction SilentlyContinue
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'OneDriveSetup' -ErrorAction SilentlyContinue
Remove-Item -LiteralPath 'HKCU:\Software\Microsoft\OneDrive' -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath "$env:LocalAppData\Microsoft\OneDrive" -Recurse -Force -ErrorAction SilentlyContinue
$data = $env:OneDrive; if (-not $data) { $data = "$env:UserProfile\OneDrive" }
if (Test-Path -LiteralPath $data) {
  $empty = $false
  try { $empty = ((Get-ChildItem -LiteralPath $data -Force -ErrorAction Stop | Measure-Object).Count -eq 0) } catch { $empty = $false }
  if ($empty) {
    try { [IO.Directory]::Delete($data, $false); [Environment]::SetEnvironmentVariable('OneDrive', $null, 'User') } catch { Write-Output "KEEP_FOLDER: $data" }
  } else { Write-Output "KEEP_FOLDER: $data" }
}
Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue
'user ok'"#;

impl SystemRunner {
    /// Runs admin ops through one UAC prompt (with a restore point first, once per batch).
    fn elevated(&self, mut ops: Vec<Op>, with_restore_point: bool) -> Result<String, InstallOutcome> {
        if ops.is_empty() {
            return Ok(String::new());
        }
        if with_restore_point && self.restore_point && !self.restore_point_done.swap(true, Ordering::SeqCst) {
            ops.insert(0, Op::RestorePoint { description: "JG Reboots".into() });
        }
        match elevated::run_elevated(&settings::exe_path(), &Job { ops: ops.clone() }, &settings::scratch_dir()) {
            Ok(results) => {
                let text: Vec<String> = results.iter().map(|r| format!("{} {}", if r.ok { "✓" } else { "✗" }, r.message)).collect();
                // A failed restore point (System Protection off) doesn't fail the tweak.
                let real_fail = results.iter().zip(&ops).any(|(r, op)| !r.ok && !matches!(op, Op::RestorePoint { .. }));
                if real_fail {
                    Err(failed(ErrorKind::Blocked, "elevated".into(), text.join("\n")))
                } else {
                    Ok(text.join("\n"))
                }
            }
            Err(ElevationError::Declined) => {
                Err(InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command: "elevated".into(), output: "UAC declined".into() })
            }
            Err(ElevationError::Failed(e)) => Err(failed(ErrorKind::Blocked, "elevated".into(), e)),
        }
    }

    fn run_app(&self, id: &str, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome {
        let Some(app) = self.catalog.app(id) else { return failed(ErrorKind::NotFound, id.into(), String::new()) };
        if self.use_cache {
            let cached = self.cache.lock().verified_file(id);
            if let Some((file, entry)) = cached {
                if let Some((program, args)) = cache::install_command(&file, &entry) {
                    events(InstallEvent::Phase(Phase::Installing));
                    events(InstallEvent::Progress(None));
                    let log = format!("From the package cache: {} ({}, {})\n", file.display(), entry.version, entry.sha256);
                    return install::run_installer(&program, &args, cancel, log);
                }
            }
        }
        self.installer.install(app, events, cancel)
    }

    fn run_download(&self, id: &str, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome {
        let begun = self.cache.lock().begin(id);
        let dir = match begun {
            Ok(d) => d,
            Err(e) => return failed(ErrorKind::DiskFull, id.into(), e.to_string()),
        };
        let r = self.download_into(id, dir, events, cancel);
        self.cache.lock().end(id, r.outcome == Outcome::Installed);
        r
    }

    fn download_into(&self, id: &str, dir: PathBuf, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome {
        let Some(app) = self.catalog.app(id) else { return failed(ErrorKind::NotFound, id.into(), String::new()) };
        match &app.source {
            Source::Winget { id: wid, installer_type, .. } => {
                let args = cache::download_args_with(wid, installer_type.as_deref(), &dir);
                let command = format!("winget {}", args.join(" "));
                events(InstallEvent::Phase(Phase::Downloading));
                let mut c = std::process::Command::new(&self.winget);
                c.args(&args);
                let r = proc::run_streaming(c, cancel, &mut |chunk| {
                    if let Some(p) = winget::parse_progress(chunk) {
                        events(InstallEvent::Progress(Some(p.fraction())));
                    }
                });
                match r {
                    Ok((Some(0), out)) => match self.cache.lock().record_winget_download(id) {
                        Ok(e) => ok(command, format!("{}\nCached {} {} ({} bytes)", winget::clean_output(&out), e.file, e.version, e.size)),
                        Err(e) => failed(ErrorKind::NoApplicableInstaller, command, e.to_string()),
                    },
                    Ok((Some(code), out)) => {
                        let kind = match winget::classify_exit(code) {
                            winget::ExitClass::Failed(k) => k,
                            _ => ErrorKind::Unknown,
                        };
                        InstallOutcome { outcome: Outcome::Failed(kind), code: Some(code), installer_code: None, command, output: winget::clean_output(&out) }
                    }
                    Ok((None, _)) => InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command, output: String::new() },
                    Err(proc::RunError::NotFound) => failed(ErrorKind::WingetMissing, command, String::new()),
                    Err(proc::RunError::Io(e)) => failed(ErrorKind::Unknown, command, e),
                }
            }
            Source::Link { url } => failed(ErrorKind::NoApplicableInstaller, url.clone(), String::new()),
            Source::GithubRelease { repo, asset, args, .. } => {
                let (data, a, tag, log) = match jgrcore::github::fetch(repo, asset, events, cancel) {
                    Ok(x) => x,
                    Err(o) => return *o,
                };
                let file = format!("{id}-{}", install::sanitize(&a.name));
                let path = dir.join(&file);
                if let Err(e) = std::fs::write(&path, &data) {
                    return failed(ErrorKind::DiskFull, a.browser_download_url, e.to_string());
                }
                let entry = CacheEntry {
                    app_id: id.into(),
                    version: tag,
                    sha256: cache::sha256_file(&path).unwrap_or_default(),
                    size: data.len() as u64,
                    file,
                    installer_type: jgrcore::github::cache_type(&a.name).into(),
                    switches: args.clone(),
                    downloaded_ms: jgrcore::queue::now_ms(),
                };
                match self.cache.lock().put(entry) {
                    Ok(()) => ok(a.browser_download_url, log),
                    Err(e) => failed(ErrorKind::DiskFull, a.browser_download_url, e.to_string()),
                }
            }
        }
    }

    fn run_tweak(&self, id: &str, enable: bool) -> InstallOutcome {
        let Some(tw) = self.tweaks.tweak(id) else { return failed(ErrorKind::NotFound, id.into(), String::new()) };
        let mut store = self.tweak_store.lock();
        let ops = tweaks::plan(tw, enable, &WinRegistry, &mut store.state);
        // Before changing anything: closing the app halfway must not lose the values to go back to.
        let _ = store.save();
        let summary: Vec<String> = ops
            .iter()
            .map(|o| match o {
                Op::RegSet { name, value, .. } => format!("{name} = {value}"),
                Op::RegDelete { name, key, .. } => format!("{} deleted", name.clone().unwrap_or_else(|| key.clone())),
                _ => String::new(),
            })
            .collect();
        let (user, admin) = tweaks::split_by_hive(ops);
        let results = elevated::execute(&Job { ops: user }, &mut WinRegistry);
        if let Some(bad) = results.iter().find(|r| !r.ok) {
            return failed(ErrorKind::Blocked, format!("tweak {id}"), bad.message.clone());
        }
        let admin_out = match self.elevated(admin, true) {
            Ok(s) => s,
            Err(o) => return o,
        };
        if !enable {
            store.state.forget(tw);
            let _ = store.save();
        }
        ok(format!("tweak {id} {}", if enable { "on" } else { "off" }), format!("{admin_out}\n{}", summary.join(" · ")))
    }

    fn run_appx(&self, name: &str) -> InstallOutcome {
        let script = tweaks::appx_remove_script(name);
        let r = elevated::execute(&Job { ops: vec![Op::PowerShell { script: script.clone() }] }, &mut WinRegistry);
        match r.first() {
            Some(x) if x.ok => ok(script, format!("{name} removed")),
            Some(x) => failed(ErrorKind::Blocked, script, x.message.clone()),
            None => failed(ErrorKind::Unknown, script, String::new()),
        }
    }

    /// Store apps for accounts created later: one elevated PowerShell for the whole list.
    fn run_provisioned(&self, names: &[String]) -> InstallOutcome {
        let list = names.iter().map(|n| format!("'{}'", tweaks::safe_package_name(n))).collect::<Vec<_>>().join(",");
        let script = format!(
            "$names = @({list}); Get-AppxProvisionedPackage -Online | Where-Object {{ $names -contains $_.DisplayName }} | \
             ForEach-Object {{ Remove-AppxProvisionedPackage -Online -PackageName $_.PackageName -ErrorAction Continue | Out-Null; Write-Output $_.DisplayName }}"
        );
        match self.elevated(vec![Op::PowerShell { script }], true) {
            Ok(out) => ok("Remove-AppxProvisionedPackage (administrator)".into(), out),
            Err(o) => o,
        }
    }

    /// Uninstalls a desktop program (or every program matching a bloat entry) with its own
    /// uninstaller, and checks that it is really gone.
    fn run_uninstall(&self, id: &str, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome {
        events(InstallEvent::Phase(Phase::Preparing));
        let list = match programs::list(&self.bloat) {
            Ok(l) => l,
            Err(e) => return failed(ErrorKind::Unknown, "list installed programs".into(), e.to_string()),
        };
        let targets: Vec<&programs::Program> = match id.strip_prefix("bloat:") {
            Some(b) => {
                let mut t: Vec<_> = list.iter().filter(|p| p.bloat.as_deref() == Some(b)).collect();
                if let Some(e) = self.bloat.entry(b) {
                    t.sort_by_key(|p| programs::pattern_rank(&e.name_pattern, &p.name));
                }
                t
            }
            None => list.iter().filter(|p| p.id.eq_ignore_ascii_case(id)).collect(),
        };
        if targets.is_empty() {
            return InstallOutcome { outcome: Outcome::AlreadyInstalled, code: None, installer_code: None, command: format!("uninstall {id}"), output: "not installed".into() };
        }
        events(InstallEvent::Phase(Phase::Installing));
        let mut output = String::new();
        // A restore point before the first program goes (once per batch, if turned on).
        // Declining that UAC prompt doesn't stop the uninstall.
        if self.restore_point && !self.restore_point_done.swap(true, Ordering::SeqCst) {
            let r = elevated::run_elevated(&settings::exe_path(), &Job { ops: vec![Op::RestorePoint { description: "JG Reboots".into() }] }, &settings::scratch_dir());
            output.push_str(&match r {
                Ok(res) => format!("restore point: {}\n", res.first().map(|x| x.message.as_str()).unwrap_or_default()),
                Err(ElevationError::Declined) => "restore point: UAC declined\n".to_string(),
                Err(ElevationError::Failed(e)) => format!("restore point: {e}\n"),
            });
        }
        let mut commands = Vec::new();
        let mut reboot = false;
        for p in targets {
            // OneDrive gets a thorough, audited removal instead of its plain uninstaller.
            if p.bloat.as_deref().and_then(|b| self.bloat.entry(b)).and_then(|e| e.method.as_deref()) == Some("onedrive") {
                match self.remove_onedrive(p, cancel, &mut output) {
                    Ok(()) => continue,
                    Err(o) => return o,
                }
            }
            let plan = programs::plan(p);
            let command = format!("{} {}", plan.program, plan.args).trim().to_string();
            commands.push(command.clone());
            output.push_str(&format!("{} ({})\n", p.name, if plan.silent { "silent" } else { "interactive" }));
            let r = proc::run_streaming(proc::powershell_command(&programs::run_script(&plan)), cancel, &mut |c| output.push_str(c));
            let code = match r {
                Ok((Some(c), _)) => c,
                Ok((None, _)) => return InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command, output },
                Err(proc::RunError::NotFound) => return failed(ErrorKind::Unknown, command, "PowerShell is not available".into()),
                Err(proc::RunError::Io(e)) => return failed(ErrorKind::Unknown, command, format!("{output}{e}")),
            };
            // Uninstallers often hand over to a copy of themselves (or show a wizard) and return
            // at once: wait for the program to really go (Cancel stops the wait).
            let wait = match code {
                1223 | 1602 => 0,
                0 | 3010 | 1641 => 10 * 60,
                _ => 10,
            };
            let gone = wait > 0 && wait_gone(&p.id, wait, cancel);
            if cancel.is_cancelled() {
                return InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: Some(code as i64), command, output };
            }
            output.push_str(&format!("exit {code}, {}\n", if gone { "removed" } else { "still installed" }));
            match code {
                3010 | 1641 => reboot = true,
                _ if gone => {}
                1618 => return InstallOutcome { outcome: Outcome::Failed(ErrorKind::InUse), code: None, installer_code: Some(code as i64), command, output },
                1223 | 1602 => return InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: Some(code as i64), command, output },
                _ => return InstallOutcome { outcome: Outcome::Failed(ErrorKind::InstallerFailed), code: None, installer_code: Some(code as i64), command, output },
            }
        }
        let outcome = if reboot { Outcome::InstalledRebootPending } else { Outcome::Installed };
        InstallOutcome { outcome, code: None, installer_code: None, command: commands.join("\n"), output }
    }

    /// Removes OneDrive the thorough way: the machine part (its stub uninstaller, its scheduled
    /// tasks and its ProgramData) through one UAC, then the user part (the Explorer sidebar entry,
    /// the start-up value, its local cache) as the user. The user's own OneDrive folder is kept
    /// when it still holds files. `Ok(())` means done; `Err` carries a Cancelled/Failed outcome.
    fn remove_onedrive(&self, p: &programs::Program, cancel: &CancelToken, output: &mut String) -> Result<(), InstallOutcome> {
        output.push_str("OneDrive (removal)\n");
        match self.elevated(vec![Op::PowerShell { script: ONEDRIVE_MACHINE.into() }], false) {
            Ok(o) => output.push_str(&format!("{o}\n")),
            Err(o) => return Err(InstallOutcome { output: format!("{output}{}", o.output), ..o }),
        }
        // The user's own part: no admin. OneDrive on Windows 11 is installed per user, and
        // `winget uninstall` (and the stub) refuse to run elevated for a per-user package, so
        // this must run in the real user's session, where HKCU is theirs too.
        let mut kept = false;
        let mut moved = false;
        let r = proc::run_streaming(proc::powershell_command(ONEDRIVE_USER), cancel, &mut |c| {
            if c.contains("KEEP_FOLDER") {
                kept = true;
            }
            if c.contains("MOVED_FILES") {
                moved = true;
            }
            output.push_str(c);
        });
        if let Err(e) = r {
            output.push_str(&format!(
                "user cleanup: {}\n",
                match e {
                    proc::RunError::NotFound => "PowerShell not available".into(),
                    proc::RunError::Io(m) => m,
                }
            ));
        }
        // Done when its uninstall entry is gone (give the stub a moment to finish).
        let gone = wait_gone(&p.id, 5 * 60, cancel);
        if cancel.is_cancelled() {
            return Err(InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command: "onedrive".into(), output: std::mem::take(output) });
        }
        output.push_str(&format!(
            "OneDrive {}{}{}\n",
            if gone { "removed" } else { "still present" },
            if kept { ", folder kept" } else { "" },
            if moved { ", Desktop/Documents copied back to your profile" } else { "" }
        ));
        Ok(())
    }

    fn run_script(&self, id: &str, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome {
        let Some(s) = self.scripts.iter().find(|s| s.id == id) else { return failed(ErrorKind::NotFound, id.into(), String::new()) };
        let dir = settings::scratch_dir();
        if !s.admin {
            return scripts::run(s, &dir, events, cancel);
        }
        events(InstallEvent::Phase(Phase::Installing));
        let (path, program, args) = scripts::file_and_command(s, &dir);
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, scripts::file_contents(s))) {
            return failed(ErrorKind::Unknown, program, e.to_string());
        }
        let r = self.elevated(vec![Op::Command { program: program.clone(), args: args.clone() }], false);
        let _ = std::fs::remove_file(&path);
        match r {
            Ok(out) => ok(format!("{program} {} (administrator)", args.join(" ")), out),
            Err(o) => o,
        }
    }

    fn run_maintenance(&self, id: &str, cancel: &CancelToken) -> InstallOutcome {
        let Some(a) = self.maintenance.action(id) else { return failed(ErrorKind::NotFound, id.into(), String::new()) };
        let command = format!("maintenance {id}");
        let (code, out) = if a.admin {
            // Repairs and caches of the whole PC: nothing a restore point would bring back.
            let job = Job { ops: vec![Op::PowerShellTimed { script: a.script.clone(), timeout_secs: a.timeout_secs }] };
            match elevated::run_elevated(&settings::exe_path(), &job, &settings::scratch_dir()) {
                Ok(r) => match r.into_iter().next() {
                    Some(x) if x.ok => (0, x.message),
                    // The script ran and failed (DISM error, time limit…): not a permission problem.
                    Some(x) => (1, x.message),
                    None => return failed(ErrorKind::Unknown, command, "no result".into()),
                },
                Err(ElevationError::Declined) => return InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command, output: "UAC declined".into() },
                Err(ElevationError::Failed(e)) => return failed(ErrorKind::Blocked, command, e),
            }
        } else {
            match proc::powershell_output(&a.script, std::time::Duration::from_secs(a.timeout_secs), cancel) {
                Ok(r) => r,
                Err(e) if cancel.is_cancelled() => return InstallOutcome { outcome: Outcome::Cancelled, code: None, installer_code: None, command, output: e },
                Err(e) => return failed(ErrorKind::Unknown, command, e),
            }
        };
        if code != 0 {
            return InstallOutcome { code: Some(code), ..failed(ErrorKind::InstallerFailed, command, out) };
        }
        let restart = a.reboot || jgrcore::maintenance::wants_reboot(&out);
        InstallOutcome { outcome: if restart { Outcome::InstalledRebootPending } else { Outcome::Installed }, code: None, installer_code: None, command, output: out }
    }

    fn run_restore(&self, path: &str) -> InstallOutcome {
        let p = PathBuf::from(path);
        let m = match backup::read_manifest(&p) {
            Ok(m) => m,
            Err(e) => return failed(ErrorKind::NotFound, path.into(), e.to_string()),
        };
        let apps: Vec<String> = m.apps.iter().map(|a| a.app.clone()).collect();
        match restore_apps(&p, &apps) {
            Ok(rep) => {
                let out = format!(
                    "{} restored, {} kept aside as .jgr-bak, {} failed{}",
                    rep.restored.len(),
                    rep.kept_aside.len(),
                    rep.failed.len(),
                    if rep.failed.is_empty() { String::new() } else { format!(": {}", rep.failed.join(", ")) }
                );
                if rep.failed.is_empty() {
                    ok(format!("restore {path}"), out)
                } else {
                    failed(ErrorKind::InstallerFailed, format!("restore {path}"), out)
                }
            }
            Err(e) => failed(ErrorKind::Unknown, path.into(), e),
        }
    }
}

/// Waits a little for an uninstaller that hands over to a copy of itself to finish.
fn wait_gone(id: &str, seconds: u32, cancel: &CancelToken) -> bool {
    let Some((hive, key)) = programs::key_of(id) else { return false };
    for _ in 0..seconds {
        if !WinRegistry.key_exists(hive, key) {
            return true;
        }
        if cancel.is_cancelled() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    !WinRegistry.key_exists(hive, key)
}

/// Puts back app settings from a backup: files, then registry keys, then VS Code extensions.
pub fn restore_apps(path: &std::path::Path, apps: &[String]) -> Result<backup::RestoreReport, String> {
    let mut rep = backup::restore_files(path, apps, &backup::system_var, &settings::scratch_dir()).map_err(|e| e.to_string())?;
    for reg in std::mem::take(&mut rep.registry) {
        let r = elevated::execute(&Job { ops: vec![Op::Command { program: "reg.exe".into(), args: vec!["import".into(), reg.display().to_string()] }] }, &mut WinRegistry);
        if r.first().is_some_and(|x| !x.ok) {
            rep.failed.push(reg.display().to_string());
        }
        let _ = std::fs::remove_file(reg);
    }
    if !rep.extensions.is_empty() {
        if let Some(code) = vscode_cli() {
            for ext in std::mem::take(&mut rep.extensions) {
                let r = elevated::execute(
                    &Job {
                        ops: vec![Op::Command {
                            program: "cmd.exe".into(),
                            args: vec!["/d".into(), "/c".into(), code.display().to_string(), "--install-extension".into(), ext.clone()],
                        }],
                    },
                    &mut WinRegistry,
                );
                if r.first().is_some_and(|x| x.ok) {
                    rep.restored.push(format!("VS Code: {ext}"));
                } else {
                    rep.failed.push(format!("VS Code: {ext}"));
                }
            }
        }
    }
    Ok(rep)
}

/// VS Code's `code.cmd`, wherever the installer put it (PATH may not have it yet).
pub fn vscode_cli() -> Option<PathBuf> {
    let candidates = [
        dirs::data_local_dir().map(|d| d.join(r"Programs\Microsoft VS Code\bin\code.cmd")),
        std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join(r"Microsoft VS Code\bin\code.cmd")),
    ];
    candidates.into_iter().flatten().find(|p| p.exists())
}

/// `code --list-extensions`, for backups.
pub fn vscode_extensions() -> Option<Vec<String>> {
    let code = vscode_cli()?;
    let mut c = std::process::Command::new("cmd.exe");
    c.args(["/d", "/c"]).arg(code).arg("--list-extensions");
    proc::hide_window(&mut c);
    let o = c.output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| backup::valid_extension_id(l)).collect())
}

/// `reg export` of one HKCU key, for backups.
pub fn reg_export(key: &str) -> Option<Vec<u8>> {
    if !key.starts_with("HKCU\\") {
        return None;
    }
    let tmp = settings::scratch_dir().join(format!("export-{}.reg", jgrcore::queue::now_ms()));
    let _ = std::fs::create_dir_all(settings::scratch_dir());
    let mut c = std::process::Command::new("reg.exe");
    c.args(["export", key]).arg(&tmp).arg("/y");
    proc::hide_window(&mut c);
    let ok = c.output().map(|o| o.status.success()).unwrap_or(false);
    let bytes = ok.then(|| std::fs::read(&tmp).ok()).flatten();
    let _ = std::fs::remove_file(&tmp);
    bytes
}

impl StepRunner for SystemRunner {
    fn run(&self, task: &Task, events: &mut dyn FnMut(InstallEvent), cancel: &CancelToken) -> InstallOutcome {
        match &task.step {
            Step::App { id } => self.run_app(id, events, cancel),
            Step::Download { id } => self.run_download(id, events, cancel),
            Step::Tweak { id, enable } => {
                events(InstallEvent::Phase(Phase::Installing));
                self.run_tweak(id, *enable)
            }
            Step::RemoveAppx { name } => {
                events(InstallEvent::Phase(Phase::Installing));
                self.run_appx(name)
            }
            Step::RemoveProvisioned { names } => {
                events(InstallEvent::Phase(Phase::Installing));
                self.run_provisioned(names)
            }
            Step::Uninstall { id, .. } => self.run_uninstall(id, events, cancel),
            Step::Maintenance { id } => {
                events(InstallEvent::Phase(Phase::Installing));
                self.run_maintenance(id, cancel)
            }
            Step::Script { id } => self.run_script(id, events, cancel),
            Step::Restore { path } => {
                events(InstallEvent::Phase(Phase::Installing));
                self.run_restore(path)
            }
            Step::Reboot => ok("reboot".into(), String::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The copy that brings Desktop, Documents… back from OneDrive, on temporary folders.
    #[cfg(windows)]
    #[test]
    fn files_brought_back_from_onedrive_never_replace_newer_ones() {
        let line = ONEDRIVE_USER.lines().find(|l| l.trim_start().starts_with("robocopy ")).unwrap();
        let flags: Vec<&str> = line.split(" | ").next().unwrap().split_whitespace().skip(3).collect();
        let d = tempfile::tempdir().unwrap();
        let (from, to) = (d.path().join("OneDrive"), d.path().join("Documents"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        let write = |p: PathBuf, text: &str, hours_ago: u64| {
            std::fs::write(&p, text).unwrap();
            let t = std::time::SystemTime::now() - std::time::Duration::from_secs(hours_ago * 3600);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        };
        write(from.join("only there.txt"), "a", 5);
        write(from.join("save.dat"), "old", 50);
        write(to.join("save.dat"), "newer", 1);
        let o = std::process::Command::new("robocopy.exe").arg(&from).arg(&to).args(&flags).output().unwrap();
        assert!(o.status.code().unwrap() < 8, "{o:?}");
        assert_eq!(std::fs::read_to_string(to.join("only there.txt")).unwrap(), "a");
        assert_eq!(std::fs::read_to_string(to.join("save.dat")).unwrap(), "newer");
    }
}
