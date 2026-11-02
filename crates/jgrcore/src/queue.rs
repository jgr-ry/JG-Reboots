//! Running a batch of steps: one at a time (Windows installers, MSI above all, refuse to
//! run two at once), one result per step, and a failure never stops the rest.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::{
    install::{InstallEvent, Outcome, Phase},
    log::BatchLog,
    steps::{Step, StepRunner, Task},
    winget::{self, ErrorKind},
};

#[derive(Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemStatus {
    Queued,
    Running,
    /// Done: installed, applied, ran fine, downloaded.
    Installed,
    /// Installed; Windows must restart to finish.
    RebootPending,
    AlreadyInstalled,
    Failed,
    Cancelled,
    /// A restart step: the batch stops here and carries on after the restart.
    AwaitingReboot,
}

impl ItemStatus {
    pub fn is_done(self) -> bool {
        !matches!(self, ItemStatus::Queued | ItemStatus::Running)
    }
    pub fn is_success(self) -> bool {
        matches!(self, ItemStatus::Installed | ItemStatus::RebootPending | ItemStatus::AlreadyInstalled | ItemStatus::AwaitingReboot)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchItem {
    pub step: Step,
    /// "app", "tweak", "script"… (same as `step.type`).
    pub kind: String,
    /// The app, tweak or script id.
    pub ref_id: String,
    pub name: String,
    pub status: ItemStatus,
    pub phase: Option<Phase>,
    /// 0..=1 while it can be measured.
    pub progress: Option<f32>,
    pub error: Option<ErrorKind>,
    /// winget's exit code as written in its docs ("0x8A150014").
    pub code: Option<String>,
    pub installer_code: Option<i64>,
    pub started_ms: Option<u64>,
    pub finished_ms: Option<u64>,
    /// One line of what happened (tweak values, script exit…), for the UI.
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatchState {
    Running,
    Finished,
    Cancelled,
    /// Stopped at a restart step; the rest runs after Windows restarts.
    AwaitingReboot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    pub id: u64,
    /// Recipe or profile name, when it came from one.
    #[serde(default)]
    pub title: Option<String>,
    pub state: BatchState,
    pub items: Vec<BatchItem>,
    pub started_ms: u64,
    pub finished_ms: Option<u64>,
    /// The log file for this batch.
    pub log_path: Option<String>,
    /// The before/after report, once written.
    #[serde(default)]
    pub report_path: Option<String>,
    /// Set when this batch continues one that stopped for a restart.
    #[serde(default)]
    pub resumed_from: Option<u64>,
}

impl Batch {
    /// Overall progress 0..=1: finished items plus the fraction of the current one.
    pub fn fraction(&self) -> f32 {
        if self.items.is_empty() {
            return 1.0;
        }
        let done = self.items.iter().filter(|i| i.status.is_done()).count() as f32;
        let current = self.items.iter().find(|i| i.status == ItemStatus::Running).and_then(|i| i.progress).unwrap_or(0.0);
        ((done + current * 0.9) / self.items.len() as f32).min(1.0)
    }

    /// The steps not run yet (after a restart step).
    pub fn remaining_steps(&self) -> Vec<Step> {
        self.items.iter().filter(|i| i.status == ItemStatus::Queued).map(|i| i.step.clone()).collect()
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Builds the batch as it looks before anything runs.
pub fn new_batch(id: u64, tasks: &[Task]) -> Batch {
    Batch {
        id,
        title: None,
        state: BatchState::Running,
        items: tasks
            .iter()
            .map(|t| BatchItem {
                step: t.step.clone(),
                kind: t.step.kind().into(),
                ref_id: t.step.ref_id(),
                name: t.name.clone(),
                status: ItemStatus::Queued,
                phase: None,
                progress: None,
                error: None,
                code: None,
                installer_code: None,
                started_ms: None,
                finished_ms: None,
                note: None,
            })
            .collect(),
        started_ms: now_ms(),
        finished_ms: None,
        log_path: None,
        report_path: None,
        resumed_from: None,
    }
}

/// Runs a batch until it ends or reaches a restart step. `on_update` gets the batch after
/// every status change and, at most every `throttle`, on progress.
pub fn run(mut batch: Batch, tasks: &[Task], runner: &dyn StepRunner, cancel: &CancelToken, log: &mut BatchLog, throttle: Duration, on_update: &mut dyn FnMut(&Batch)) -> Batch {
    batch.log_path = log.path().map(|p| p.display().to_string());
    log.start(tasks);
    on_update(&batch);
    let mut reboot = false;

    for (i, task) in tasks.iter().enumerate() {
        if cancel.is_cancelled() {
            break;
        }
        // Already resolved (winget missing, see below).
        if batch.items[i].status.is_done() {
            continue;
        }
        if task.step == Step::Reboot {
            let it = &mut batch.items[i];
            it.status = ItemStatus::AwaitingReboot;
            it.started_ms = Some(now_ms());
            log.note(&format!("── Restart needed: {} step(s) will run after Windows restarts ──\n\n", tasks.len() - i - 1));
            reboot = true;
            break;
        }
        {
            let it = &mut batch.items[i];
            it.status = ItemStatus::Running;
            it.started_ms = Some(now_ms());
            it.phase = Some(Phase::Preparing);
        }
        on_update(&batch);

        let mut last = Instant::now() - throttle;
        let started = Instant::now();
        let result = runner.run(
            task,
            &mut |ev| {
                let it = &mut batch.items[i];
                let force = match ev {
                    InstallEvent::Phase(p) => {
                        let changed = it.phase != Some(p);
                        it.phase = Some(p);
                        changed
                    }
                    InstallEvent::Progress(p) => {
                        it.progress = p;
                        false
                    }
                };
                if force || last.elapsed() >= throttle {
                    last = Instant::now();
                    on_update(&batch);
                }
            },
            cancel,
        );

        let it = &mut batch.items[i];
        it.finished_ms = Some(now_ms());
        it.phase = None;
        it.progress = None;
        it.code = result.code.map(winget::hex);
        it.installer_code = result.installer_code;
        (it.status, it.error) = match result.outcome {
            Outcome::Installed => (ItemStatus::Installed, None),
            Outcome::InstalledRebootPending => (ItemStatus::RebootPending, None),
            Outcome::AlreadyInstalled => (ItemStatus::AlreadyInstalled, None),
            Outcome::Cancelled => (ItemStatus::Cancelled, Some(ErrorKind::Cancelled)),
            Outcome::Failed(k) => (ItemStatus::Failed, Some(k)),
        };
        if task.step.kind() != "app" && task.step.kind() != "download" {
            it.note = result.output.lines().map(str::trim).rfind(|l| !l.is_empty()).map(|l| l.chars().take(200).collect());
        }
        log.item(task, it, &result, started.elapsed());
        // Without winget nothing else can work: say it once, not N times.
        if it.error == Some(ErrorKind::WingetMissing) {
            for (j, later) in batch.items.iter_mut().enumerate().skip(i + 1) {
                if tasks[j].winget {
                    later.status = ItemStatus::Failed;
                    later.error = Some(ErrorKind::WingetMissing);
                    later.finished_ms = Some(now_ms());
                }
            }
        }
        // An installer the user closed (or a declined UAC prompt) only skips that item.
        on_update(&batch);
    }

    let cancelled = cancel.is_cancelled();
    if !reboot {
        for it in batch.items.iter_mut().filter(|it| !it.status.is_done()) {
            it.status = ItemStatus::Cancelled;
            it.error = Some(ErrorKind::Cancelled);
        }
    }
    batch.state = if reboot {
        BatchState::AwaitingReboot
    } else if cancelled {
        BatchState::Cancelled
    } else {
        BatchState::Finished
    };
    batch.finished_ms = Some(now_ms());
    log.finish(&batch);
    on_update(&batch);
    batch
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalog::Catalog, install::InstallOutcome, steps::Context, tweaks::TweakCatalog};
    use std::sync::Mutex;

    fn tasks(steps: Vec<Step>) -> Vec<Task> {
        let c = Catalog::bundled().unwrap();
        let tw = TweakCatalog::bundled().unwrap();
        let m = crate::maintenance::MaintenanceCatalog::bundled().unwrap();
        let ctx = Context { catalog: &c, tweaks: &tw, scripts: &[], maintenance: &m, lang: "es" };
        steps.iter().map(|s| ctx.task(s).unwrap()).collect()
    }
    fn apps(ids: &[&str]) -> Vec<Task> {
        tasks(ids.iter().map(|id| Step::App { id: id.to_string() }).collect())
    }

    /// Runs according to a script: ref id → outcome.
    struct Scripted(Vec<(&'static str, Outcome)>, Mutex<Vec<String>>);
    impl StepRunner for Scripted {
        fn run(&self, task: &Task, ev: &mut dyn FnMut(InstallEvent), _: &CancelToken) -> InstallOutcome {
            let id = task.step.ref_id();
            self.1.lock().unwrap().push(id.clone());
            ev(InstallEvent::Phase(Phase::Downloading));
            ev(InstallEvent::Progress(Some(0.5)));
            ev(InstallEvent::Phase(Phase::Installing));
            let o = self.0.iter().find(|(x, _)| *x == id).map(|x| x.1.clone()).unwrap_or(Outcome::Installed);
            InstallOutcome {
                code: matches!(o, Outcome::Failed(_)).then_some(0x8A150014u32 as i32),
                outcome: o,
                installer_code: None,
                command: format!("install {id}"),
                output: "out\nlast line".into(),
            }
        }
    }

    #[test]
    fn a_failure_does_not_stop_the_batch() {
        let a = apps(&["chrome", "vlc", "git"]);
        let inst = Scripted(vec![("vlc", Outcome::Failed(ErrorKind::NotFound))], Mutex::default());
        let dir = tempfile::tempdir().unwrap();
        let mut log = BatchLog::create(dir.path(), 1).unwrap();
        let mut updates = 0;
        let b = run(new_batch(1, &a), &a, &inst, &CancelToken::new(), &mut log, Duration::ZERO, &mut |_| updates += 1);
        let st: Vec<_> = b.items.iter().map(|i| i.status).collect();
        assert_eq!(st, [ItemStatus::Installed, ItemStatus::Failed, ItemStatus::Installed]);
        assert_eq!(b.items[1].error, Some(ErrorKind::NotFound));
        assert_eq!(b.items[1].code.as_deref(), Some("0x8A150014"));
        assert_eq!(b.items[1].kind, "app");
        assert_eq!(b.state, BatchState::Finished);
        assert_eq!(b.fraction(), 1.0);
        assert!(updates >= 6);
        let text = std::fs::read_to_string(log.path().unwrap()).unwrap();
        assert!(text.contains("VLC") && text.contains("0x8A150014") && text.contains("install vlc"));
    }

    #[test]
    fn cancelling_marks_the_rest() {
        let a = apps(&["chrome", "vlc", "git"]);
        let inst = Scripted(vec![], Mutex::default());
        let cancel = CancelToken::new();
        let dir = tempfile::tempdir().unwrap();
        let mut log = BatchLog::create(dir.path(), 2).unwrap();
        let c2 = cancel.clone();
        let b = run(new_batch(2, &a), &a, &inst, &cancel, &mut log, Duration::ZERO, &mut |b| {
            if b.items[0].status == ItemStatus::Installed {
                c2.cancel();
            }
        });
        assert_eq!(b.state, BatchState::Cancelled);
        assert_eq!(b.items[0].status, ItemStatus::Installed);
        assert!(b.items[1..].iter().all(|i| i.status == ItemStatus::Cancelled));
        assert_eq!(inst.1.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_restart_step_stops_and_keeps_the_rest() {
        let tw = TweakCatalog::bundled().unwrap();
        let t = tasks(vec![Step::App { id: "chrome".into() }, Step::Tweak { id: tw.tweaks[0].id.clone(), enable: true }, Step::Reboot, Step::App { id: "vlc".into() }]);
        let inst = Scripted(vec![], Mutex::default());
        let dir = tempfile::tempdir().unwrap();
        let mut log = BatchLog::create(dir.path(), 4).unwrap();
        let b = run(new_batch(4, &t), &t, &inst, &CancelToken::new(), &mut log, Duration::ZERO, &mut |_| {});
        assert_eq!(b.state, BatchState::AwaitingReboot);
        assert_eq!(b.items[2].status, ItemStatus::AwaitingReboot);
        assert_eq!(b.items[1].note.as_deref(), Some("last line"));
        assert_eq!(b.remaining_steps(), [Step::App { id: "vlc".into() }]);
        assert_eq!(*inst.1.lock().unwrap(), ["chrome", tw.tweaks[0].id.as_str()]);
    }

    #[test]
    fn missing_winget_is_reported_once_and_spares_signed_downloads() {
        let a = apps(&["chrome", "astra-zip", "vlc"]);
        struct NoWinget(Mutex<Vec<String>>);
        impl StepRunner for NoWinget {
            fn run(&self, task: &Task, _: &mut dyn FnMut(InstallEvent), _: &CancelToken) -> InstallOutcome {
                self.0.lock().unwrap().push(task.step.ref_id());
                let outcome = if task.winget { Outcome::Failed(ErrorKind::WingetMissing) } else { Outcome::Installed };
                InstallOutcome { outcome, code: None, installer_code: None, command: String::new(), output: String::new() }
            }
        }
        let inst = NoWinget(Mutex::default());
        let dir = tempfile::tempdir().unwrap();
        let mut log = BatchLog::create(dir.path(), 3).unwrap();
        let b = run(new_batch(3, &a), &a, &inst, &CancelToken::new(), &mut log, Duration::ZERO, &mut |_| {});
        assert_eq!(*inst.0.lock().unwrap(), ["chrome", "astra-zip"]);
        assert_eq!(b.items[1].status, ItemStatus::Installed);
        assert_eq!(b.items[2].error, Some(ErrorKind::WingetMissing));
    }

    #[test]
    fn interactive_installers_go_last() {
        let a = crate::steps::order_apps(apps(&["battlenet", "chrome", "vlc"]));
        assert_eq!(a.iter().map(|x| x.step.ref_id()).collect::<Vec<_>>(), ["chrome", "vlc", "battlenet"]);
    }
}
