//! The commands the UI calls (docs/API.md lists them with their arguments and results).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{atomic::Ordering, Arc},
    time::Duration,
};

use jgrcore::{
    backup::{self, Manifest, RestoreReport},
    cache::CacheEntry,
    detect::{self, Detection, WingetInfo},
    diag::{self, Check},
    elevated::{self, ElevationError, Job, Op},
    history::{self, Computer},
    icons::{self, IconCache},
    install::SystemInstaller,
    inventory::{self, DriverHint, Inventory},
    log::{self, BatchLog},
    pending::{self, Pending},
    profile::{Imported, Profile},
    queue::{self, Batch, BatchState, CancelToken, ItemStatus},
    recipes::{self, Recipe},
    registry::{Hive, RegValue, Registry, WinRegistry},
    report::{self, Snapshot},
    scripts::Script,
    steps::{self, Context, Step},
    tweaks::{self, AppxApp, Tweak, TweakGroup},
    Catalog, Error, Source,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::{inside, lang, runner::SystemRunner, settings, winget_path, AppState, CmdResult, Running};

const MAX_IMPORT: u64 = 1 << 20;

fn other(e: impl std::fmt::Display) -> Error {
    Error::Other(e.to_string())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(other)
}

// ── Catalog, PC and icons ───────────────────────────────────────────────

#[tauri::command]
pub fn get_catalog(state: State<'_, AppState>) -> Catalog {
    (*state.catalog).clone()
}

#[tauri::command(rename_all = "camelCase")]
pub async fn detect_installed(state: State<'_, AppState>) -> CmdResult<Detection> {
    let catalog = state.catalog.clone();
    blocking(move || detect::detect(&catalog, &winget_path(), &settings::scratch_dir())).await
}

#[tauri::command(rename_all = "camelCase")]
pub async fn winget_info() -> CmdResult<WingetInfo> {
    blocking(|| detect::winget_info(&winget_path())).await
}

fn windows_build() -> u32 {
    match WinRegistry.get(Hive::LocalMachine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber") {
        Some(RegValue::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

#[tauri::command(rename_all = "camelCase")]
pub fn system_info(state: State<'_, AppState>) -> serde_json::Value {
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let build = windows_build();
    serde_json::json!({
        "os": os,
        "version": env!("CARGO_PKG_VERSION"),
        "mica": *state.mica.lock(),
        "locale": sys_locale::get_locale(),
        "logsDir": settings::logs_dir(),
        "dataDir": settings::data_dir(),
        "portable": settings::is_portable(),
        "resume": state.resume,
        "build": build,
        "win11": build >= 22000,
        "computer": history::computer_name(),
    })
}

/// Icons already cached (id → data URL). Missing ones are looked up in the background and
/// arrive as `icons://update` events ({ id, url }).
#[tauri::command(rename_all = "camelCase")]
pub fn app_icons(app: AppHandle, state: State<'_, AppState>) -> HashMap<String, String> {
    let cache = IconCache::new(settings::icons_dir());
    let mut out = HashMap::new();
    let mut missing = Vec::new();
    for a in &state.catalog.apps {
        if a.icon.as_deref().is_some_and(|i| i.starts_with("builtin:")) {
            continue;
        }
        if let Some(u) = cache.get(&a.id) {
            out.insert(a.id.clone(), u);
        }
        if cache.needs_fetch(&a.id) {
            missing.push(a.clone());
        }
    }
    if state.settings.lock().load_icons && !missing.is_empty() {
        let mut busy = state.icons_busy.lock();
        missing.retain(|a| busy.insert(a.id.clone()));
        drop(busy);
        if !missing.is_empty() {
            std::thread::spawn(move || {
                // A few at a time: fast, without hammering anyone.
                let chunks: Vec<Vec<jgrcore::App>> = missing.chunks(missing.len().div_ceil(4).max(1)).map(|c| c.to_vec()).collect();
                let handles: Vec<_> = chunks
                    .into_iter()
                    .map(|chunk| {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            let cache = IconCache::new(settings::icons_dir());
                            for a in chunk {
                                match icons::fetch(&a) {
                                    Some((bytes, mime)) => {
                                        if let Ok(url) = cache.store(&a.id, &bytes, mime) {
                                            let _ = app.emit("icons://update", serde_json::json!({ "id": a.id, "url": url }));
                                        }
                                    }
                                    None => cache.store_failure(&a.id),
                                }
                                app.state::<AppState>().icons_busy.lock().remove(&a.id);
                            }
                        })
                    })
                    .collect();
                for h in handles {
                    let _ = h.join();
                }
            });
        }
    }
    out
}

// ── Profiles, recipes, scripts ───────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesInfo {
    profiles: Vec<Profile>,
    warning: Option<String>,
}

#[tauri::command(rename_all = "camelCase")]
pub fn list_profiles(state: State<'_, AppState>) -> ProfilesInfo {
    ProfilesInfo { profiles: state.profiles.lock().list().to_vec(), warning: state.profiles_warning.lock().take() }
}

#[tauri::command(rename_all = "camelCase")]
pub fn save_profile(state: State<'_, AppState>, id: Option<String>, name: String, apps: Vec<String>) -> CmdResult<Profile> {
    state.profiles.lock().upsert(id.as_deref(), &name, &apps, &state.catalog)
}

#[tauri::command(rename_all = "camelCase")]
pub fn delete_profile(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.profiles.lock().delete(&id)
}

#[tauri::command(rename_all = "camelCase")]
pub fn export_profile(state: State<'_, AppState>, id: String, path: String) -> CmdResult<()> {
    let json = state.profiles.lock().export(&id)?;
    jgrcore::fsutil::write_atomic(Path::new(&path), json.as_bytes())?;
    Ok(())
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImportedFile {
    Profile(Imported),
    #[serde(rename_all = "camelCase")]
    Recipe {
        recipe: Recipe,
        dropped: usize,
    },
}

/// Imports a `.jgr` file: a profile or a recipe.
#[tauri::command(rename_all = "camelCase")]
pub fn import_file(state: State<'_, AppState>, path: String) -> CmdResult<ImportedFile> {
    if std::fs::metadata(&path)?.len() > MAX_IMPORT {
        return Err(Error::Profile("the file is too big".into()));
    }
    let json = std::fs::read_to_string(&path)?;
    match recipes::file_kind(&json).as_deref() {
        Some(recipes::RECIPE_FORMAT) => {
            let check = step_checker(&state);
            let (recipe, dropped) = state.recipes.lock().import(&json, &check)?;
            Ok(ImportedFile::Recipe { recipe, dropped })
        }
        _ => Ok(ImportedFile::Profile(state.profiles.lock().import(&json, &state.catalog)?)),
    }
}

fn step_checker(state: &AppState) -> impl Fn(&Step) -> bool {
    let catalog = state.catalog.clone();
    let tw = state.tweaks.clone();
    let m = state.maintenance.clone();
    let scripts = state.scripts.lock().list().to_vec();
    move |s: &Step| {
        // Maintenance that deletes for good or cuts the network never goes in a recipe, even an
        // imported one.
        if let Step::Maintenance { id } = s {
            if !m.action(id).is_some_and(|a| a.recipe) {
                return false;
            }
        }
        Context { catalog: &catalog, tweaks: &tw, scripts: &scripts, maintenance: &m, lang: "es" }.task(s).is_ok()
    }
}

#[tauri::command(rename_all = "camelCase")]
pub fn list_recipes(state: State<'_, AppState>) -> Vec<Recipe> {
    state.recipes.lock().list().to_vec()
}

#[tauri::command(rename_all = "camelCase")]
pub fn save_recipe(state: State<'_, AppState>, recipe: Recipe) -> CmdResult<Recipe> {
    let check = step_checker(&state);
    state.recipes.lock().upsert(recipe, &check)
}

#[tauri::command(rename_all = "camelCase")]
pub fn delete_recipe(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.recipes.lock().delete(&id)
}

#[tauri::command(rename_all = "camelCase")]
pub fn export_recipe(state: State<'_, AppState>, id: String, path: String) -> CmdResult<()> {
    let json = state.recipes.lock().export(&id)?;
    jgrcore::fsutil::write_atomic(Path::new(&path), json.as_bytes())?;
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
pub fn list_scripts(state: State<'_, AppState>) -> Vec<Script> {
    state.scripts.lock().list().to_vec()
}

#[tauri::command(rename_all = "camelCase")]
pub fn save_script(state: State<'_, AppState>, script: Script) -> CmdResult<Script> {
    state.scripts.lock().upsert(script)
}

#[tauri::command(rename_all = "camelCase")]
pub fn delete_script(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.scripts.lock().delete(&id)
}

// ── Batches ──────────────────────────────────────────────────────────────

/// What the PC looks like now, for the before/after report.
/// Scheduled tasks on this PC that aren't disabled, or None when the query couldn't run.
fn query_enabled_tasks() -> Option<std::collections::HashSet<String>> {
    if !cfg!(windows) {
        return Some(Default::default());
    }
    jgrcore::proc::powershell_json(
        "Get-ScheduledTask | Where-Object { $_.State -ne 'Disabled' } | ForEach-Object { $_.TaskPath + $_.TaskName } | ConvertTo-Json -Compress",
        Duration::from_secs(60),
    )
    .ok()
    .map(|v| match v {
        serde_json::Value::Array(a) => a.into_iter().filter_map(|x| x.as_str().map(String::from)).collect(),
        serde_json::Value::String(s) => std::iter::once(s).collect(),
        _ => Default::default(),
    })
}

/// A tweak is on when its registry values match and none of its telemetry tasks are still
/// enabled. When the task list couldn't be read, a task-bearing tweak counts as off (we can't
/// claim it is on without proof) so a backup never stores a state it didn't confirm.
fn tweak_on(t: &jgrcore::tweaks::Tweak, enabled: &Option<std::collections::HashSet<String>>) -> bool {
    tweaks::is_on(t, &WinRegistry) && (t.tasks.is_empty() || enabled.as_ref().is_some_and(|e| !t.tasks.iter().any(|p| e.contains(p))))
}

fn tweaks_needing_tasks(tw: &jgrcore::tweaks::TweakCatalog) -> Option<std::collections::HashSet<String>> {
    if tw.tweaks.iter().any(|t| !t.tasks.is_empty()) {
        query_enabled_tasks()
    } else {
        Some(Default::default())
    }
}

fn snapshot(catalog: &Catalog, tw: &jgrcore::tweaks::TweakCatalog) -> Snapshot {
    let det = detect::detect(catalog, &winget_path(), &settings::scratch_dir());
    let inv = inventory::read().ok();
    Snapshot {
        taken_ms: queue::now_ms(),
        computer: history::computer_name(),
        os: inv.as_ref().map(|i| i.os.name.clone()).unwrap_or_default(),
        installed: det.installed,
        tweaks_on: {
            let enabled = tweaks_needing_tasks(tw);
            tw.tweaks.iter().filter(|t| tweak_on(t, &enabled)).map(|t| t.id.clone()).collect()
        },
        volumes: inv.as_ref().map(|i| i.volumes.clone()).unwrap_or_default(),
        problem_devices: inv.as_ref().map(|i| i.problem_devices.len()).unwrap_or(0),
    }
}

fn status_text(lang: &str, s: ItemStatus) -> String {
    let es = lang != "en";
    match s {
        ItemStatus::Installed => {
            if es {
                "Hecho"
            } else {
                "Done"
            }
        }
        ItemStatus::RebootPending => {
            if es {
                "Hecho · reinicia para terminar"
            } else {
                "Done · restart to finish"
            }
        }
        ItemStatus::AlreadyInstalled => {
            if es {
                "Ya estaba"
            } else {
                "Already there"
            }
        }
        ItemStatus::Failed => "Error",
        ItemStatus::Cancelled => {
            if es {
                "Cancelado"
            } else {
                "Cancelled"
            }
        }
        ItemStatus::AwaitingReboot => {
            if es {
                "Reinicio"
            } else {
                "Restart"
            }
        }
        ItemStatus::Queued => {
            if es {
                "Pendiente"
            } else {
                "Pending"
            }
        }
        ItemStatus::Running => {
            if es {
                "En curso"
            } else {
                "Running"
            }
        }
    }
    .to_string()
}

pub(crate) fn launch(app: &AppHandle, state: &AppState, steps: Vec<Step>, title: Option<String>, order: bool, resumed_from: Option<u64>, restarts: u32) -> CmdResult<Batch> {
    let mut running = state.running.lock();
    if running.as_ref().is_some_and(|r| r.batch.state == BatchState::Running) {
        return Err(Error::Busy);
    }
    let settings_now = state.settings.lock().clone();
    let lang = lang(&settings_now.language);
    let scripts = state.scripts.lock().list().to_vec();
    let ctx = Context { catalog: &state.catalog, tweaks: &state.tweaks, scripts: &scripts, maintenance: &state.maintenance, lang: &lang };
    let mut tasks = Vec::new();
    for s in &steps {
        // Steps that can't run here (an app from a newer catalog…) are left out, not fatal.
        if let Ok(t) = ctx.task(s) {
            tasks.push(t);
        }
    }
    if tasks.is_empty() {
        return Err(Error::Other("nothing to do".into()));
    }
    if order {
        tasks = steps::order_apps(tasks);
    }
    let id = state.next_batch.fetch_add(1, Ordering::Relaxed) + 1;
    let mut batch = queue::new_batch(id, &tasks);
    batch.title = title.clone();
    batch.resumed_from = resumed_from;
    let cancel = CancelToken::new();
    *running = Some(Running { batch: batch.clone(), cancel: cancel.clone() });
    drop(running);

    let runner = SystemRunner {
        catalog: state.catalog.clone(),
        tweaks: state.tweaks.clone(),
        bloat: state.bloat.clone(),
        maintenance: state.maintenance.clone(),
        scripts,
        tweak_store: state.tweak_store.clone(),
        cache: state.cache.clone(),
        use_cache: settings_now.use_cache,
        restore_point: settings_now.restore_point,
        restore_point_done: Default::default(),
        installer: SystemInstaller::new(settings::downloads_dir()),
        winget: winget_path(),
    };
    let shared = state.running.clone();
    let catalog = state.catalog.clone();
    let tw = state.tweaks.clone();
    let app2 = app.clone();
    std::thread::Builder::new()
        .name(format!("batch-{id}"))
        .spawn(move || {
            let logs = settings::logs_dir();
            let mut blog = BatchLog::create(&logs, id).unwrap_or_else(|_| BatchLog::disabled());
            let publish = |b: &Batch| {
                if let Some(r) = shared.lock().as_mut() {
                    r.batch = b.clone();
                }
                let _ = app2.emit("batch://update", b);
            };
            let only_downloads = tasks.iter().all(|t| matches!(t.step, Step::Download { .. }));
            let want_report = settings_now.reports && !only_downloads;
            let before = want_report.then(|| snapshot(&catalog, &tw));
            let mut publish_mut = publish;
            let mut b = queue::run(batch, &tasks, &runner, &cancel, &mut blog, Duration::from_millis(120), &mut publish_mut);
            // Save what's left before anything slow (the report), so "Restart now" can't lose it.
            // Published again so the UI knows the steps are safe and offers the restart.
            if b.state == BatchState::AwaitingReboot {
                let remaining = b.remaining_steps();
                if !remaining.is_empty() {
                    let p = Pending { from_batch: b.id, title: b.title.clone(), steps: remaining, saved_ms: queue::now_ms(), restarts: restarts + 1 };
                    if pending::save(&settings::data_dir(), &p).is_ok() {
                        let _ = pending::register_run_once(&mut WinRegistry, &settings::exe_path());
                    }
                }
                publish_mut(&b);
            }

            if let Some(before) = before {
                let after = snapshot(&catalog, &tw);
                let when = log::timestamp(time::macros::format_description!("[day]/[month]/[year] [hour]:[minute]"));
                let html = report::html(&b, &before, &after, &catalog, &tw, &lang, &when, &|s| status_text(&lang, s));
                let dir = settings::reports_dir();
                let path = dir.join(format!("{}_{}.html", log::timestamp(time::macros::format_description!("[year]-[month]-[day]_[hour][minute][second]")), b.id));
                if jgrcore::fsutil::write_atomic(&path, html.as_bytes()).is_ok() {
                    b.report_path = Some(path.display().to_string());
                }
                log::prune_ext(&dir, "html", settings_now.keep_logs);
            }
            let machine = history::machine_id(&WinRegistry, &history::computer_name());
            let os = before_os(&b);
            let state = app2.state::<AppState>();
            let _ = state.history.lock().record(&machine, &history::computer_name(), &os, &b);
            publish_mut(&b);
            log::prune(&logs, settings_now.keep_logs);
        })
        .map_err(other)?;

    Ok(state.running.lock().as_ref().map(|r| r.batch.clone()).unwrap())
}

fn before_os(_b: &Batch) -> String {
    match WinRegistry.get(Hive::LocalMachine, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "ProductName") {
        Some(RegValue::String(s)) => {
            // ProductName still says "Windows 10" on Windows 11.
            if windows_build() >= 22000 {
                s.replace("Windows 10", "Windows 11")
            } else {
                s
            }
        }
        _ => String::new(),
    }
}

/// Installs catalog apps (interactive installers last).
#[tauri::command(rename_all = "camelCase")]
pub fn start_batch(app: AppHandle, state: State<'_, AppState>, app_ids: Vec<String>, title: Option<String>) -> CmdResult<Batch> {
    let mut seen = Vec::new();
    let steps = app_ids
        .into_iter()
        .filter(|id| {
            !seen.contains(id) && {
                seen.push(id.clone());
                true
            }
        })
        .map(|id| Step::App { id })
        .collect();
    launch(&app, &state, steps, title, true, None, 0)
}

/// Runs any list of steps as they are (tweaks, scripts, downloads…).
#[tauri::command(rename_all = "camelCase")]
pub fn start_steps(app: AppHandle, state: State<'_, AppState>, steps: Vec<Step>, title: Option<String>) -> CmdResult<Batch> {
    launch(&app, &state, steps, title, false, None, 0)
}

#[tauri::command(rename_all = "camelCase")]
pub fn start_recipe(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<Batch> {
    let r = state.recipes.lock().get(&id).cloned().ok_or_else(|| other("no such recipe"))?;
    launch(&app, &state, r.steps, Some(r.name), false, None, 0)
}

#[tauri::command(rename_all = "camelCase")]
pub fn cancel_batch(state: State<'_, AppState>) {
    if let Some(r) = state.running.lock().as_ref() {
        r.cancel.cancel();
    }
}

#[tauri::command(rename_all = "camelCase")]
pub fn current_batch(state: State<'_, AppState>) -> Option<Batch> {
    state.running.lock().as_ref().map(|r| r.batch.clone())
}

#[tauri::command(rename_all = "camelCase")]
pub fn pending_info() -> Option<Pending> {
    pending::load(&settings::data_dir())
}

/// Carries on with the steps saved before the restart.
#[tauri::command(rename_all = "camelCase")]
pub fn resume_pending(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Batch> {
    let p = pending::load(&settings::data_dir()).ok_or_else(|| other("nothing to resume"))?;
    pending::clear(&settings::data_dir(), &mut WinRegistry);
    if p.steps.is_empty() {
        return Err(other("nothing to resume"));
    }
    launch(&app, &state, p.steps, p.title, false, Some(p.from_batch), p.restarts)
}

#[tauri::command(rename_all = "camelCase")]
pub fn discard_pending() {
    pending::clear(&settings::data_dir(), &mut WinRegistry);
}

/// Restarts Windows in a few seconds (JG Reboots carries on afterwards).
#[tauri::command(rename_all = "camelCase")]
pub fn reboot_now() -> CmdResult<()> {
    let r = elevated::execute(
        &Job { ops: vec![Op::Command { program: "shutdown.exe".into(), args: vec!["/r".into(), "/t".into(), "5".into(), "/c".into(), "JG Reboots".into()] }] },
        &mut WinRegistry,
    );
    match r.first() {
        Some(x) if x.ok => Ok(()),
        Some(x) => Err(other(&x.message)),
        None => Err(other("could not restart")),
    }
}

// ── Tweaks ───────────────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TweakInfo {
    #[serde(flatten)]
    tweak: Tweak,
    on: bool,
    admin: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppxInfo {
    #[serde(flatten)]
    app: AppxApp,
    installed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TweaksInfo {
    groups: Vec<TweakGroup>,
    tweaks: Vec<TweakInfo>,
    appx: Vec<AppxInfo>,
    win11: bool,
}

#[tauri::command(rename_all = "camelCase")]
pub async fn get_tweaks(state: State<'_, AppState>) -> CmdResult<TweaksInfo> {
    let tw = state.tweaks.clone();
    blocking(move || {
        let names: Vec<String> = tw.appx.iter().map(|a| a.name.clone()).collect();
        let installed: Vec<String> = if cfg!(windows) {
            jgrcore::proc::powershell_json(&tweaks::appx_list_script(&names), Duration::from_secs(60))
                .ok()
                .map(|v| match v {
                    serde_json::Value::Array(a) => a.into_iter().filter_map(|x| x.as_str().map(String::from)).collect(),
                    serde_json::Value::String(s) => vec![s],
                    _ => vec![],
                })
                .unwrap_or_default()
        } else {
            vec![]
        };
        let enabled_tasks = tweaks_needing_tasks(&tw);
        TweaksInfo {
            groups: tw.groups.clone(),
            tweaks: tw
                .tweaks
                .iter()
                .filter(|t| tweaks::available(t, &WinRegistry))
                .map(|t| TweakInfo { on: tweak_on(t, &enabled_tasks), admin: t.admin(), tweak: t.clone() })
                .collect(),
            appx: tw.appx.iter().map(|a| AppxInfo { installed: installed.contains(&a.name), app: a.clone() }).collect(),
            win11: windows_build() >= 22000,
        }
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TweakChange {
    id: String,
    enable: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TweakResult {
    id: String,
    ok: bool,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResult {
    results: Vec<TweakResult>,
    /// Explorer must restart, or the user sign out / restart, for some changes to show.
    restart: String,
    declined: bool,
}

/// Applies tweak changes and removes Store apps with at most one UAC prompt (and a restore
/// point first when machine settings change).
#[tauri::command(rename_all = "camelCase")]
pub async fn apply_tweaks(state: State<'_, AppState>, changes: Vec<TweakChange>, remove_appx: Vec<String>) -> CmdResult<ApplyResult> {
    let tw = state.tweaks.clone();
    let store = state.tweak_store.clone();
    let want_rp = state.settings.lock().restore_point;
    let catalog = state.catalog.clone();
    let result = blocking(move || {
        let mut results = Vec::new();
        let mut admin_ops = Vec::new();
        let mut admin_owner = Vec::new();
        let mut restart = tweaks::Restart::None;
        let mut applied: Vec<String> = Vec::new();
        let mut st = store.lock();
        for c in &changes {
            let Some(t) = tw.tweak(&c.id) else { continue };
            let ops = tweaks::plan(t, c.enable, &WinRegistry, &mut st.state);
            // Before changing anything: closing the app halfway must not lose the values to go back to.
            let _ = st.save();
            let (user, admin) = tweaks::split_by_hive(ops);
            let r = elevated::execute(&Job { ops: user }, &mut WinRegistry);
            let bad = r.iter().find(|x| !x.ok).map(|x| x.message.clone());
            if !admin.is_empty() {
                admin_owner.push((c.id.clone(), admin.len()));
                admin_ops.extend(admin);
            }
            if bad.is_none() {
                applied.push(c.id.clone());
            }
            results.push(TweakResult { id: c.id.clone(), ok: bad.is_none(), message: bad.unwrap_or_default() });
            restart = match (restart, t.restart) {
                (tweaks::Restart::Reboot, _) | (_, tweaks::Restart::Reboot) => tweaks::Restart::Reboot,
                (tweaks::Restart::SignOut, _) | (_, tweaks::Restart::SignOut) => tweaks::Restart::SignOut,
                (tweaks::Restart::Explorer, _) | (_, tweaks::Restart::Explorer) => tweaks::Restart::Explorer,
                _ => tweaks::Restart::None,
            };
        }
        // Appearance tweaks (animations, mouse, menus, colors) only show after a sign-out
        // otherwise. Push them into the running session now so they take effect immediately.
        let ids: Vec<&str> = applied.iter().map(String::as_str).collect();
        if let Some(script) = tweaks::live_refresh_script(&ids) {
            let cancel = jgrcore::CancelToken::new();
            let _ = jgrcore::proc::powershell_output(&script, std::time::Duration::from_secs(30), &cancel);
        }
        let mut declined = false;
        if !admin_ops.is_empty() {
            if want_rp {
                admin_ops.insert(0, Op::RestorePoint { description: "JG Reboots".into() });
            }
            let offset = usize::from(want_rp);
            match elevated::run_elevated(&settings::exe_path(), &Job { ops: admin_ops }, &settings::scratch_dir()) {
                Ok(r) => {
                    let mut i = offset;
                    for (id, n) in admin_owner {
                        let slice = &r[i.min(r.len())..(i + n).min(r.len())];
                        i += n;
                        if let Some(bad) = slice.iter().find(|x| !x.ok) {
                            if let Some(t) = results.iter_mut().find(|x| x.id == id) {
                                t.ok = false;
                                t.message = bad.message.clone();
                            }
                        }
                    }
                }
                Err(e) => {
                    declined = e == ElevationError::Declined;
                    let msg = match e {
                        ElevationError::Declined => "UAC declined".to_string(),
                        ElevationError::Failed(m) => m,
                    };
                    for (id, _) in admin_owner {
                        if let Some(t) = results.iter_mut().find(|x| x.id == id) {
                            t.ok = false;
                            t.message = msg.clone();
                        }
                    }
                }
            }
        }
        for c in changes.iter().filter(|c| !c.enable && results.iter().any(|r| r.id == c.id && r.ok)) {
            if let Some(t) = tw.tweak(&c.id) {
                st.state.forget(t);
            }
        }
        let _ = st.save();
        drop(st);
        for name in &remove_appx {
            let r = elevated::execute(&Job { ops: vec![Op::PowerShell { script: tweaks::appx_remove_script(name) }] }, &mut WinRegistry);
            let x = r.into_iter().next();
            results.push(TweakResult { id: name.clone(), ok: x.as_ref().is_some_and(|x| x.ok), message: x.map(|x| x.message).unwrap_or_default() });
        }
        let _ = catalog;
        ApplyResult { results, restart: format!("{restart:?}").to_lowercase(), declined }
    })
    .await?;
    Ok(result)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn restart_explorer() -> CmdResult<()> {
    blocking(tweaks::restart_explorer).await?.map_err(other)
}

// ── Inventory ────────────────────────────────────────────────────────────

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct InventoryInfo {
    inventory: Inventory,
    hints: Vec<DriverHint>,
}

#[tauri::command(rename_all = "camelCase")]
pub async fn get_inventory(state: State<'_, AppState>, refresh: bool) -> CmdResult<InventoryInfo> {
    if !refresh {
        if let Some(inv) = state.inventory.lock().clone() {
            return Ok(InventoryInfo { hints: inventory::driver_hints(&inv), inventory: inv });
        }
    }
    let inv = blocking(inventory::read).await?.map_err(other)?;
    *state.inventory.lock() = Some(inv.clone());
    Ok(InventoryInfo { hints: inventory::driver_hints(&inv), inventory: inv })
}

/// Opens a Windows page: deviceManager, windowsUpdate, appInstaller, restore, storage.
#[tauri::command(rename_all = "camelCase")]
pub fn open_system_page(page: String) -> CmdResult<()> {
    // A Store app's page, to install again something removed: `store:<product id>`.
    if let Some(id) = page.strip_prefix("store:") {
        if id.is_empty() || id.len() > 20 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(other("bad product id"));
        }
        return std::process::Command::new("explorer.exe").arg(format!("ms-windows-store://pdp/?productid={id}")).spawn().map(|_| ()).map_err(other);
    }
    let (program, arg) = match page.as_str() {
        "security" => ("explorer.exe", "ms-settings:windowsdefender"),
        "apps" => ("explorer.exe", "ms-settings:appsfeatures"),
        "deviceManager" => ("mmc.exe", "devmgmt.msc"),
        "windowsUpdate" => ("explorer.exe", "ms-settings:windowsupdate-optionalupdates"),
        "appInstaller" => ("explorer.exe", "ms-windows-store://pdp/?productid=9NBLGGH4NNS1"),
        "restore" => ("rstrui.exe", ""),
        "storage" => ("explorer.exe", "ms-settings:storagesense"),
        "display" => ("explorer.exe", "ms-settings:display-advanced"),
        "activation" => ("explorer.exe", "ms-settings:activation"),
        "power" => ("explorer.exe", "ms-settings:powersleep"),
        "updates" => ("explorer.exe", "ms-settings:windowsupdate"),
        "deviceSecurity" => ("explorer.exe", "windowsdefender://devicesecurity"),
        _ => return Err(other("unknown page")),
    };
    let mut c = std::process::Command::new(program);
    if !arg.is_empty() {
        c.arg(arg);
    }
    c.spawn().map(|_| ()).map_err(other)
}

// ── Config backups ───────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupApp {
    app: String,
    name: String,
    files: usize,
    size: u64,
    close_first: bool,
}

#[tauri::command(rename_all = "camelCase")]
pub async fn backup_info(state: State<'_, AppState>) -> CmdResult<Vec<BackupApp>> {
    let configs = state.configs.clone();
    let catalog = state.catalog.clone();
    blocking(move || {
        let sizes = backup::sizes(&configs, &backup::system_var);
        configs
            .apps
            .iter()
            .map(|a| {
                let (files, size) = sizes.get(&a.app).copied().unwrap_or((0, 0));
                BackupApp { app: a.app.clone(), name: catalog.app(&a.app).map(|x| x.name.clone()).unwrap_or_else(|| a.app.clone()), files, size, close_first: a.close_first }
            })
            .collect()
    })
    .await
}

const OWN_FILES: [&str; 4] = ["profiles.json", "recipes.json", "scripts.json", "settings.json"];

#[tauri::command(rename_all = "camelCase")]
pub async fn create_backup(state: State<'_, AppState>, path: String, apps: Vec<String>) -> CmdResult<Manifest> {
    let configs = state.configs.clone();
    let catalog = state.catalog.clone();
    let tw = state.tweaks.clone();
    blocking(move || {
        let own = OWN_FILES.iter().filter_map(|n| std::fs::read(settings::sub(n)).ok().map(|b| (n.to_string(), b))).collect();
        let installed = detect::detect(&catalog, &winget_path(), &settings::scratch_dir()).installed;
        let enabled_tasks = tweaks_needing_tasks(&tw);
        let tweaks_on = tw.tweaks.iter().filter(|t| tweak_on(t, &enabled_tasks)).map(|t| t.id.clone()).collect();
        let chosen = configs.apps.iter().filter(|a| apps.contains(&a.app)).collect();
        backup::create(
            Path::new(&path),
            backup::BackupInput { computer: history::computer_name(), own, installed_apps: installed, tweaks_on, apps: chosen },
            &backup::system_var,
            &crate::runner::reg_export,
            &crate::runner::vscode_extensions,
        )
    })
    .await?
}

#[tauri::command(rename_all = "camelCase")]
pub fn read_backup(path: String) -> CmdResult<Manifest> {
    backup::read_manifest(Path::new(&path))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    files: RestoreReport,
    profiles: usize,
    recipes: usize,
    scripts: usize,
}

/// Puts back the chosen apps' settings and, if asked, JG Reboots' profiles, recipes and
/// scripts (merged with what's here: nothing is replaced).
#[tauri::command(rename_all = "camelCase")]
pub async fn restore_backup(state: State<'_, AppState>, path: String, apps: Vec<String>, own: bool) -> CmdResult<RestoreResult> {
    let p = PathBuf::from(&path);
    let p2 = p.clone();
    let files = blocking(move || crate::runner::restore_apps(&p2, &apps)).await?.map_err(other)?;
    let (mut np, mut nr, mut ns) = (0, 0, 0);
    if own {
        #[derive(Deserialize)]
        struct P {
            profiles: Vec<Profile>,
        }
        #[derive(Deserialize)]
        struct R {
            recipes: Vec<Recipe>,
        }
        #[derive(Deserialize)]
        struct S {
            scripts: Vec<Script>,
        }
        if let Some(f) = backup::read_own(&p, "scripts.json").ok().and_then(|b| serde_json::from_slice::<S>(&b).ok()) {
            let mut st = state.scripts.lock();
            let mut list = st.list().to_vec();
            for s in f.scripts {
                if !list.iter().any(|x| x.id == s.id) {
                    list.push(s);
                    ns += 1;
                }
            }
            st.replace_all(list)?;
        }
        if let Some(f) = backup::read_own(&p, "profiles.json").ok().and_then(|b| serde_json::from_slice::<P>(&b).ok()) {
            let mut st = state.profiles.lock();
            for pr in f.profiles {
                if !st.list().iter().any(|x| x.name == pr.name) && st.upsert(None, &pr.name, &pr.apps, &state.catalog).is_ok() {
                    np += 1;
                }
            }
        }
        if let Some(f) = backup::read_own(&p, "recipes.json").ok().and_then(|b| serde_json::from_slice::<R>(&b).ok()) {
            let check = step_checker(&state);
            let mut st = state.recipes.lock();
            for mut r in f.recipes {
                if st.list().iter().any(|x| x.name == r.name) {
                    continue;
                }
                r.id = String::new();
                r.steps.retain(|s| check(s));
                if st.upsert(r, &check).is_ok() {
                    nr += 1;
                }
            }
        }
    }
    Ok(RestoreResult { files, profiles: np, recipes: nr, scripts: ns })
}

// ── History, logs, files ─────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryInfo {
    computers: Vec<Computer>,
    current: String,
}

#[tauri::command(rename_all = "camelCase")]
pub fn list_history(state: State<'_, AppState>) -> HistoryInfo {
    HistoryInfo { computers: state.history.lock().computers(), current: history::machine_id(&WinRegistry, &history::computer_name()) }
}

#[tauri::command(rename_all = "camelCase")]
pub fn forget_computer(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.history.lock().forget(&id)
}

/// Opens a report or log with the default app. Only files in JG Reboots' data folder.
#[tauri::command(rename_all = "camelCase")]
pub fn open_data_file(app: AppHandle, path: String) -> CmdResult<()> {
    let p = inside(&settings::data_dir(), &path)?;
    app.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(other)
}

#[tauri::command(rename_all = "camelCase")]
pub fn read_log(path: String) -> CmdResult<String> {
    let p = inside(&settings::logs_dir(), &path)?;
    if p.extension().is_none_or(|e| e != "log") {
        return Err(other("not a JG Reboots log"));
    }
    Ok(std::fs::read_to_string(p)?)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogFile {
    path: String,
    name: String,
    size: u64,
}

#[tauri::command(rename_all = "camelCase")]
pub fn list_logs() -> Vec<LogFile> {
    log::list(&settings::logs_dir())
        .into_iter()
        .map(|p| LogFile {
            name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            size: std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0),
            path: p.display().to_string(),
        })
        .collect()
}

/// Opens one of our folders: logs, reports, cache, data.
#[tauri::command(rename_all = "camelCase")]
pub fn open_folder(app: AppHandle, which: String) -> CmdResult<()> {
    let dir = match which.as_str() {
        "logs" => settings::logs_dir(),
        "reports" => settings::reports_dir(),
        "cache" => settings::cache_dir(),
        "data" => settings::data_dir(),
        _ => return Err(other("unknown folder")),
    };
    std::fs::create_dir_all(&dir)?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(other)
}

/// Opens an app's page, a driver download page or a catalog link. Only known URLs.
#[tauri::command(rename_all = "camelCase")]
pub fn open_app_url(app: AppHandle, state: State<'_, AppState>, url: String) -> CmdResult<()> {
    let known = state.catalog.apps.iter().any(|a| a.homepage == url || matches!(&a.source, Source::Link { url: u } if *u == url))
        || url == inventory::INTEL_DRIVERS
        || url == inventory::AMD_DRIVERS
        || url == "https://github.com/jgr-ry/JG-Reboots"
        || url == jgrcore::theme::CURSORS_SOURCE
        || jgrcore::windows_mods::WindowsMods::bundled().is_ok_and(|w| w.urls().any(|u| u == url))
        || state.bloat.antivirus.iter().any(|a| a.removal_tool_url.as_deref() == Some(url.as_str()));
    if !known || !url.starts_with("https://") {
        return Err(other("unknown link"));
    }
    app.opener().open_url(url, None::<&str>).map_err(other)
}

// ── Package cache ────────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheInfo {
    dir: String,
    entries: Vec<CacheEntry>,
    total: u64,
}

#[tauri::command(rename_all = "camelCase")]
pub fn cache_info(state: State<'_, AppState>) -> CacheInfo {
    let c = state.cache.lock();
    CacheInfo { dir: c.dir.display().to_string(), entries: c.entries(), total: c.total_size() }
}

#[tauri::command(rename_all = "camelCase")]
pub fn cache_remove(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.cache.lock().remove(&id)
}

#[tauri::command(rename_all = "camelCase")]
pub fn cache_clear(state: State<'_, AppState>) -> CmdResult<()> {
    state.cache.lock().clear()
}

// ── Diagnostics and portable mode ────────────────────────────────────────

#[tauri::command(rename_all = "camelCase")]
pub async fn run_diagnostics() -> CmdResult<Vec<Check>> {
    blocking(|| diag::run(&winget_path())).await
}

/// `winget source reset --force` as administrator (fixes most "source" errors).
#[tauri::command(rename_all = "camelCase")]
pub async fn repair_winget_sources() -> CmdResult<()> {
    blocking(|| {
        let job = Job { ops: vec![Op::Command { program: "winget".into(), args: vec!["source".into(), "reset".into(), "--force".into(), "--disable-interactivity".into()] }] };
        match elevated::run_elevated(&settings::exe_path(), &job, &settings::scratch_dir()) {
            Ok(r) if r.iter().all(|x| x.ok) => Ok(()),
            Ok(r) => Err(other(r.into_iter().map(|x| x.message).collect::<Vec<_>>().join("; "))),
            Err(ElevationError::Declined) => Err(other("UAC declined")),
            Err(ElevationError::Failed(e)) => Err(other(e)),
        }
    })
    .await?
}

/// A zip with diagnostics, the inventory, settings and the latest logs, to attach to a
/// bug report.
#[tauri::command(rename_all = "camelCase")]
pub async fn export_diagnostics(state: State<'_, AppState>, path: String) -> CmdResult<()> {
    let inv = state.inventory.lock().clone();
    let settings_json = serde_json::to_vec_pretty(&*state.settings.lock()).unwrap_or_default();
    blocking(move || {
        let checks = diag::run(&winget_path());
        let mut files = vec![
            ("diagnostics.json".to_string(), serde_json::to_vec_pretty(&checks).unwrap_or_default()),
            ("settings.json".to_string(), settings_json),
            (
                "about.json".to_string(),
                serde_json::to_vec_pretty(&serde_json::json!({ "version": env!("CARGO_PKG_VERSION"), "portable": settings::is_portable(), "build": windows_build() }))
                    .unwrap_or_default(),
            ),
        ];
        let inv = inv.or_else(|| inventory::read().ok());
        if let Some(i) = inv {
            files.push(("inventory.json".into(), serde_json::to_vec_pretty(&i).unwrap_or_default()));
        }
        for p in log::list(&settings::logs_dir()).into_iter().take(5) {
            if let Ok(b) = std::fs::read(&p) {
                files.push((format!("logs/{}", p.file_name().unwrap().to_string_lossy()), b));
            }
        }
        diag::bundle(Path::new(&path), &files)
    })
    .await?
}

#[tauri::command(rename_all = "camelCase")]
pub fn portable_info() -> serde_json::Value {
    serde_json::json!({ "portable": settings::is_portable(), "exe": settings::exe_path(), "dataDir": settings::data_dir() })
}

/// Copies JG Reboots to `dir` (a USB stick, say) ready to run in portable mode, with your data.
#[tauri::command(rename_all = "camelCase")]
pub async fn make_portable(dir: String) -> CmdResult<String> {
    blocking(move || settings::make_portable(Path::new(&dir)).map(|p| p.display().to_string()).map_err(Error::from)).await?
}

// ── Cleanup: installed programs and antivirus ─────────────────────────────

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupInfo {
    programs: Vec<jgrcore::programs::Program>,
    security: jgrcore::programs::SecurityInfo,
    bloat: jgrcore::programs::BloatCatalog,
}

/// The junk list (for the recipe editor's picker).
#[tauri::command]
pub fn get_bloat(state: State<'_, AppState>) -> jgrcore::programs::BloatCatalog {
    (*state.bloat).clone()
}

/// Desktop programs (with the junk flagged) and the antivirus Windows Security knows about.
#[tauri::command(rename_all = "camelCase")]
pub async fn cleanup_info(state: State<'_, AppState>) -> CmdResult<CleanupInfo> {
    let bloat = state.bloat.clone();
    blocking(move || {
        let programs = jgrcore::programs::list(&bloat)?;
        let security = jgrcore::programs::security(&programs, &bloat);
        Ok(CleanupInfo { programs, security, bloat: (*bloat).clone() })
    })
    .await?
}

// ── Settings ─────────────────────────────────────────────────────────────

#[tauri::command(rename_all = "camelCase")]
pub fn get_settings(state: State<'_, AppState>) -> settings::Settings {
    state.settings.lock().clone()
}

#[tauri::command(rename_all = "camelCase")]
pub fn set_settings(state: State<'_, AppState>, settings: settings::Settings) -> CmdResult<settings::Settings> {
    let s = settings.sanitized();
    settings::save(&s)?;
    *state.settings.lock() = s.clone();
    Ok(s)
}

#[allow(dead_code)]
fn _assert_send(_: Arc<AppState>) {}

// ── Optimize: maintenance, power, startup ───────────────────────────────

/// One elevated PowerShell script, its output or an error ("UAC declined" when refused).
fn run_admin_ps(script: String) -> Result<String, Error> {
    match elevated::run_elevated(&settings::exe_path(), &Job { ops: vec![Op::PowerShell { script }] }, &settings::scratch_dir()) {
        Ok(r) if r.iter().all(|x| x.ok) => Ok(r.into_iter().map(|x| x.message).collect::<Vec<_>>().join("\n")),
        Ok(r) => Err(other(r.into_iter().map(|x| x.message).collect::<Vec<_>>().join("; "))),
        Err(ElevationError::Declined) => Err(other("UAC declined")),
        Err(ElevationError::Failed(e)) => Err(other(e)),
    }
}

/// Runs a script as the user; on a non-zero exit, as administrator (one UAC prompt).
fn run_ps_maybe_admin(script: String) -> Result<String, Error> {
    let cancel = jgrcore::CancelToken::new();
    match jgrcore::proc::powershell_output(&script, std::time::Duration::from_secs(120), &cancel) {
        Ok((0, out)) => Ok(out),
        // 2: this PC doesn't offer that plan; asking for administrator wouldn't change it.
        Ok((2, out)) => Err(other(format!("unavailable: {}", out.trim()))),
        Ok(_) => run_admin_ps(script),
        Err(e) => Err(other(e)),
    }
}

#[tauri::command(rename_all = "camelCase")]
pub fn get_maintenance(state: State<'_, AppState>) -> jgrcore::maintenance::MaintenanceCatalog {
    (*state.maintenance).clone()
}

/// How much each cleaning action would free, as far as the user can see (admin folders may
/// read low). A few seconds.
#[tauri::command(rename_all = "camelCase")]
pub async fn measure_maintenance(state: State<'_, AppState>) -> CmdResult<std::collections::BTreeMap<String, u64>> {
    let m = state.maintenance.clone();
    blocking(move || {
        if !cfg!(windows) {
            return Ok(Default::default());
        }
        let v = jgrcore::proc::powershell_json(&jgrcore::maintenance::measure_all_script(&m), std::time::Duration::from_secs(180)).map_err(other)?;
        Ok(jgrcore::maintenance::parse_measures(&v))
    })
    .await?
}

#[tauri::command(rename_all = "camelCase")]
pub async fn get_power() -> CmdResult<jgrcore::power::PowerInfo> {
    blocking(|| {
        if !cfg!(windows) {
            return Err(other("needs Windows"));
        }
        Ok(jgrcore::power::parse(jgrcore::proc::powershell_json(jgrcore::power::READ_SCRIPT, std::time::Duration::from_secs(60)).map_err(other)?))
    })
    .await?
}

/// Makes a plan the active one. `guid` must be a plan GUID.
#[tauri::command(rename_all = "camelCase")]
pub async fn set_power_plan(guid: String) -> CmdResult<()> {
    if !jgrcore::power::valid_guid(&guid) {
        return Err(other("not a power plan"));
    }
    blocking(move || run_ps_maybe_admin(format!("powercfg.exe /setactive {guid}; if ($LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }}")).map(|_| ())).await?
}

/// Turns on High performance (`high`) or Ultimate performance (`ultimate`).
#[tauri::command(rename_all = "camelCase")]
pub async fn add_power_plan(kind: String) -> CmdResult<()> {
    let script = match kind.as_str() {
        "high" => jgrcore::power::add_plan_script(jgrcore::power::HIGH, "High performance|Alto rendimiento"),
        "ultimate" => jgrcore::power::add_plan_script(jgrcore::power::ULTIMATE, "Ultimate|ximo rendimiento"),
        _ => return Err(other("unknown plan")),
    };
    blocking(move || run_ps_maybe_admin(script).map(|_| ())).await?
}

/// Hibernation on or off (`powercfg /hibernate`, administrator). Off deletes hiberfil.sys.
#[tauri::command(rename_all = "camelCase")]
pub async fn set_hibernation(enable: bool) -> CmdResult<()> {
    let script = format!("powercfg.exe /hibernate {}; if ($LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }}", if enable { "on" } else { "off" });
    blocking(move || run_admin_ps(script).map(|_| ())).await?
}

#[tauri::command(rename_all = "camelCase")]
pub async fn list_startup() -> CmdResult<Vec<jgrcore::startup::StartupItem>> {
    blocking(|| {
        if !cfg!(windows) {
            return Err(other("needs Windows"));
        }
        Ok(jgrcore::startup::parse(jgrcore::proc::powershell_json(jgrcore::startup::LIST_SCRIPT, std::time::Duration::from_secs(60)).map_err(other)?))
    })
    .await?
}

/// Turns a startup entry on or off like Task Manager (entries for everyone need administrator).
#[tauri::command(rename_all = "camelCase")]
pub async fn set_startup(location: jgrcore::startup::Location, name: String, enable: bool) -> CmdResult<()> {
    if !jgrcore::startup::valid_name(&name) {
        return Err(other("bad name"));
    }
    let script = jgrcore::startup::set_script(location, &name, enable);
    blocking(move || {
        if location.admin() {
            run_admin_ps(script).map(|_| ())
        } else {
            let cancel = jgrcore::CancelToken::new();
            match jgrcore::proc::powershell_output(&script, std::time::Duration::from_secs(60), &cancel) {
                Ok((0, _)) => Ok(()),
                Ok((c, out)) => Err(other(format!("exit {c}: {}", out.trim()))),
                Err(e) => Err(other(e)),
            }
        }
    })
    .await?
}

// ── Health: disks, battery, platform… ───────────────────────────────────

/// What the health check can read as the user (a few seconds), with the administrator part
/// from earlier in this session, when there is one.
#[tauri::command(rename_all = "camelCase")]
pub async fn get_health(state: State<'_, AppState>, refresh: bool) -> CmdResult<jgrcore::health::Health> {
    let cache = state.health.clone();
    blocking(move || {
        if refresh {
            // A fresh reading: the administrator part (temperatures, counters) would be stale.
            cache.lock().1 = None;
        }
        let (user, admin) = cache.lock().clone();
        let user = match user {
            Some(u) if !refresh => u,
            _ => {
                if !cfg!(windows) {
                    return Err(other("needs Windows"));
                }
                let u = jgrcore::proc::powershell_json(jgrcore::health::USER_SCRIPT, std::time::Duration::from_secs(120)).map_err(other)?;
                cache.lock().0 = Some(u.clone());
                u
            }
        };
        Ok(jgrcore::health::build(user, admin))
    })
    .await?
}

/// The full check: SMART, reliability counters, TPM, BitLocker and battery wear, as
/// administrator (one UAC prompt).
#[tauri::command(rename_all = "camelCase")]
pub async fn get_health_admin(state: State<'_, AppState>) -> CmdResult<jgrcore::health::Health> {
    let cache = state.health.clone();
    blocking(move || {
        let out = run_admin_ps(jgrcore::health::ADMIN_SCRIPT.to_string())?;
        let admin = jgrcore::proc::parse_json_output(&out).map_err(other)?;
        let user = match cache.lock().0.clone() {
            Some(u) => u,
            None => jgrcore::proc::powershell_json(jgrcore::health::USER_SCRIPT, std::time::Duration::from_secs(120)).map_err(other)?,
        };
        *cache.lock() = (Some(user.clone()), Some(admin.clone()));
        Ok(jgrcore::health::build(user, Some(admin)))
    })
    .await?
}

// ── Installed apps: where they are, open them ───────────────────────────

/// Finds where these catalog apps are installed (a second or two for the whole list).
#[tauri::command(rename_all = "camelCase")]
pub async fn locate_apps(state: State<'_, AppState>, ids: Vec<String>) -> CmdResult<Vec<jgrcore::locate::AppLocation>> {
    let catalog = state.catalog.clone();
    let cache = state.locations.clone();
    blocking(move || {
        let apps: Vec<&jgrcore::App> = ids.iter().filter_map(|id| catalog.app(id)).filter(|a| a.source.installable()).collect();
        if apps.is_empty() || !cfg!(windows) {
            return Ok(Vec::new());
        }
        let v = jgrcore::proc::powershell_json(&jgrcore::locate::script(&apps), std::time::Duration::from_secs(90)).map_err(other)?;
        let found = jgrcore::locate::parse(v);
        let mut c = cache.lock();
        for l in &found {
            c.insert(l.id.clone(), l.clone());
        }
        Ok(found)
    })
    .await?
}

fn location(state: &AppState, id: &str) -> CmdResult<jgrcore::locate::AppLocation> {
    state.locations.lock().get(id).cloned().filter(|l| l.found()).ok_or_else(|| other("not found"))
}

/// Opens an installed app the way the Start menu does.
#[tauri::command(rename_all = "camelCase")]
pub fn open_app(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let l = location(&state, &id)?;
    if let Some(app_id) = &l.app_id {
        return std::process::Command::new("explorer.exe").arg(format!("shell:AppsFolder\\{app_id}")).spawn().map(|_| ()).map_err(other);
    }
    let exe = l.exe.ok_or_else(|| other("no program"))?;
    let mut c = std::process::Command::new(&exe);
    if let Some(dir) = &l.folder {
        c.current_dir(dir);
    }
    c.spawn().map(|_| ()).map_err(other)
}

/// Shows the app's folder in Explorer, with its program selected.
#[tauri::command(rename_all = "camelCase")]
pub fn reveal_app(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let l = location(&state, &id)?;
    let mut c = std::process::Command::new("explorer.exe");
    match (&l.exe, &l.folder) {
        (Some(exe), _) if !exe.contains('"') => {
            #[cfg(windows)]
            {
                // Explorer reads `/select,"path"` itself: Rust's own quoting would break it.
                use std::os::windows::process::CommandExt;
                c.raw_arg(format!("/select,\"{exe}\""));
            }
            #[cfg(not(windows))]
            c.arg(exe);
        }
        (_, Some(dir)) => {
            c.arg(dir);
        }
        _ => return Err(other("no folder")),
    }
    c.spawn().map(|_| ()).map_err(other)
}

/// Puts a shortcut to the app on the desktop; returns its path.
#[tauri::command(rename_all = "camelCase")]
pub async fn app_desktop_shortcut(state: State<'_, AppState>, id: String) -> CmdResult<String> {
    let l = location(&state, &id)?;
    let name = state.catalog.app(&id).map(|a| a.name.clone()).unwrap_or(id);
    let script = jgrcore::locate::desktop_shortcut_script(&name, &l).ok_or_else(|| other("nothing to point to"))?;
    blocking(move || {
        let cancel = jgrcore::CancelToken::new();
        match jgrcore::proc::powershell_output(&script, std::time::Duration::from_secs(30), &cancel) {
            Ok((0, out)) => Ok(out.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_string()),
            Ok((c, out)) => Err(other(format!("exit {c}: {}", out.trim()))),
            Err(e) => Err(other(e)),
        }
    })
    .await?
}

// ── Personalize: the macOS theme ─────────────────────────────────────────

fn theme_dir() -> Result<std::path::PathBuf, Error> {
    jgrcore::theme::macos_dir().ok_or_else(|| other("no LOCALAPPDATA"))
}

fn read_theme_status(dir: &std::path::Path) -> Result<jgrcore::theme::ThemeStatus, Error> {
    let v = jgrcore::proc::powershell_json(&jgrcore::theme::status_script(dir), std::time::Duration::from_secs(60)).map_err(other)?;
    serde_json::from_value(v).map_err(other)
}

/// Which parts of the macOS theme are on right now.
#[tauri::command(rename_all = "camelCase")]
pub async fn theme_status() -> CmdResult<jgrcore::theme::ThemeStatus> {
    blocking(|| {
        if !cfg!(windows) {
            return Err(other("needs Windows"));
        }
        read_theme_status(&theme_dir()?)
    })
    .await?
}

/// Turns parts of the macOS theme on or off. Sounds, cursors and desktop icons are the
/// user's own settings (HKCU, never elevated, or they would land in another profile); the
/// folder icon is for the whole PC and asks for administrator once.
#[tauri::command(rename_all = "camelCase")]
pub async fn apply_theme(parts: Vec<jgrcore::theme::Part>, enable: bool) -> CmdResult<jgrcore::theme::ThemeStatus> {
    blocking(move || {
        if !cfg!(windows) {
            return Err(other("needs Windows"));
        }
        let dir = theme_dir()?;
        if enable {
            jgrcore::theme::extract(&dir)?;
        }
        let mut parts = parts;
        parts.sort_by_key(|p| p.key());
        parts.dedup();
        let (admin, user): (Vec<_>, Vec<_>) = parts.into_iter().partition(|p| p.admin());
        if !user.is_empty() {
            let script: String = user.iter().map(|p| format!("& {{\n{}\n}}\n", jgrcore::theme::script(*p, &dir, enable))).collect();
            let cancel = jgrcore::CancelToken::new();
            match jgrcore::proc::powershell_output(&script, std::time::Duration::from_secs(120), &cancel) {
                Ok((0, _)) => {}
                Ok((c, out)) => return Err(other(format!("PowerShell exited with {c}: {}", out.trim()))),
                Err(e) => return Err(other(e)),
            }
        }
        for p in admin {
            run_admin_ps(jgrcore::theme::script(p, &dir, enable))?;
        }
        read_theme_status(&dir)
    })
    .await?
}

/// The cursor packs (folders with an `install.inf`) in a folder the user picked.
#[tauri::command(rename_all = "camelCase")]
pub async fn find_cursor_packs(dir: String) -> CmdResult<Vec<jgrcore::theme::CursorPack>> {
    blocking(move || Ok(jgrcore::theme::find_cursor_packs(std::path::Path::new(&dir)))).await?
}

/// Copies one of the user's cursor packs next to the theme and applies it as the user
/// (never elevated: cursors are a per-user setting). Turning "Cursors" off undoes it.
#[tauri::command(rename_all = "camelCase")]
pub async fn apply_cursor_pack(dir: String) -> CmdResult<jgrcore::theme::ThemeStatus> {
    blocking(move || {
        if !cfg!(windows) {
            return Err(other("needs Windows"));
        }
        let pack = jgrcore::theme::read_cursor_pack(std::path::Path::new(&dir))?;
        let macos = theme_dir()?;
        let themes = macos.parent().ok_or_else(|| other("no themes folder"))?.to_path_buf();
        let script = jgrcore::theme::install_cursor_pack(&pack, &themes, &macos)?;
        let cancel = jgrcore::CancelToken::new();
        match jgrcore::proc::powershell_output(&script, std::time::Duration::from_secs(120), &cancel) {
            Ok((0, _)) => {}
            Ok((c, out)) => return Err(other(format!("PowerShell exited with {c}: {}", out.trim()))),
            Err(e) => return Err(other(e)),
        }
        read_theme_status(&macos)
    })
    .await?
}
