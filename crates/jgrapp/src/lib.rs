//! JG Reboots desktop shell: Tauri commands over the `jgrcore` engine.
//! The contract with the UI is in docs/API.md.

mod settings;

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use jgrcore::{
    detect::{self, Detection, WingetInfo},
    install::SystemInstaller,
    log::{self, BatchLog},
    profile::{Imported, Profile, ProfileStore},
    queue::{self, Batch, BatchState, CancelToken},
    Catalog, Error, Source,
};
use parking_lot::Mutex;
use serde::Serialize;
use settings::Settings;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

type CmdResult<T> = Result<T, Error>;

/// The largest `.jgr` we read (a real one is a few hundred bytes).
const MAX_PROFILE_FILE: u64 = 1 << 20;

struct Running {
    batch: Batch,
    cancel: CancelToken,
}

pub struct AppState {
    catalog: Arc<Catalog>,
    profiles: Mutex<ProfileStore>,
    /// Problem found opening profiles.json, shown once by the UI.
    profiles_warning: Mutex<Option<String>>,
    settings: Mutex<Settings>,
    running: Arc<Mutex<Option<Running>>>,
    next_batch: AtomicU64,
    mica: Mutex<bool>,
}

fn winget_path() -> PathBuf {
    PathBuf::from("winget")
}

// ── Catalog and detection ────────────────────────────────────────────────

#[tauri::command]
fn get_catalog(state: State<'_, AppState>) -> Catalog {
    (*state.catalog).clone()
}

#[tauri::command(rename_all = "camelCase")]
async fn detect_installed(state: State<'_, AppState>) -> CmdResult<Detection> {
    let catalog = state.catalog.clone();
    tauri::async_runtime::spawn_blocking(move || detect::detect(&catalog, &winget_path(), &settings::scratch_dir())).await.map_err(|e| Error::Other(e.to_string()))
}

#[tauri::command(rename_all = "camelCase")]
async fn winget_info() -> WingetInfo {
    tauri::async_runtime::spawn_blocking(|| detect::winget_info(&winget_path())).await.unwrap_or(WingetInfo { available: false, version: None })
}

// ── Profiles ─────────────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfilesInfo {
    profiles: Vec<Profile>,
    warning: Option<String>,
}

#[tauri::command(rename_all = "camelCase")]
fn list_profiles(state: State<'_, AppState>) -> ProfilesInfo {
    ProfilesInfo { profiles: state.profiles.lock().list().to_vec(), warning: state.profiles_warning.lock().take() }
}

#[tauri::command(rename_all = "camelCase")]
fn save_profile(state: State<'_, AppState>, id: Option<String>, name: String, apps: Vec<String>) -> CmdResult<Profile> {
    state.profiles.lock().upsert(id.as_deref(), &name, &apps, &state.catalog)
}

#[tauri::command(rename_all = "camelCase")]
fn delete_profile(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.profiles.lock().delete(&id)
}

/// Writes the profile to `path` (chosen by the user in a save dialog).
#[tauri::command(rename_all = "camelCase")]
fn export_profile(state: State<'_, AppState>, id: String, path: String) -> CmdResult<()> {
    let json = state.profiles.lock().export(&id)?;
    jgrcore::fsutil::write_atomic(Path::new(&path), json.as_bytes())?;
    Ok(())
}

/// Reads a `.jgr` file (chosen by the user in an open dialog).
#[tauri::command(rename_all = "camelCase")]
fn import_profile(state: State<'_, AppState>, path: String) -> CmdResult<Imported> {
    let meta = std::fs::metadata(&path)?;
    if meta.len() > MAX_PROFILE_FILE {
        return Err(Error::Profile("the file is too big to be a profile".into()));
    }
    let json = std::fs::read_to_string(&path)?;
    state.profiles.lock().import(&json, &state.catalog)
}

// ── Installing ───────────────────────────────────────────────────────────

/// Starts installing `app_ids` (in the order given, interactive installers last). Progress
/// arrives as `batch://update` events; the returned batch is the starting state.
#[tauri::command(rename_all = "camelCase")]
fn start_batch(app: AppHandle, state: State<'_, AppState>, app_ids: Vec<String>) -> CmdResult<Batch> {
    let mut running = state.running.lock();
    if running.as_ref().is_some_and(|r| r.batch.state == BatchState::Running) {
        return Err(Error::Busy);
    }
    let mut apps = Vec::new();
    for id in &app_ids {
        let a = state.catalog.app(id).ok_or_else(|| Error::Other(format!("unknown app {id}")))?;
        if a.source.installable() && !apps.iter().any(|x: &jgrcore::App| x.id == a.id) {
            apps.push(a.clone());
        }
    }
    if apps.is_empty() {
        return Err(Error::Other("nothing to install".into()));
    }
    let apps = queue::install_order(apps);
    let id = state.next_batch.fetch_add(1, Ordering::Relaxed) + 1;
    let batch = queue::new_batch(id, &apps);
    let cancel = CancelToken::new();
    *running = Some(Running { batch: batch.clone(), cancel: cancel.clone() });
    drop(running);

    let shared = state.running.clone();
    let keep = state.settings.lock().keep_logs;
    std::thread::Builder::new()
        .name(format!("batch-{id}"))
        .spawn(move || {
            let logs = settings::logs_dir();
            let mut blog = BatchLog::create(&logs, id).unwrap_or_else(|_| BatchLog::disabled());
            let installer = SystemInstaller::new(settings::downloads_dir());
            let mut publish = |b: &Batch| {
                if let Some(r) = shared.lock().as_mut() {
                    r.batch = b.clone();
                }
                let _ = app.emit("batch://update", b);
            };
            queue::run(batch, &apps, &installer, &cancel, &mut blog, Duration::from_millis(120), &mut publish);
            log::prune(&logs, keep);
        })
        .map_err(|e| Error::Other(e.to_string()))?;

    Ok(state.running.lock().as_ref().map(|r| r.batch.clone()).unwrap())
}

#[tauri::command(rename_all = "camelCase")]
fn cancel_batch(state: State<'_, AppState>) {
    if let Some(r) = state.running.lock().as_ref() {
        r.cancel.cancel();
    }
}

/// The batch running now, or the last one (so the UI can recover after a reload).
#[tauri::command(rename_all = "camelCase")]
fn current_batch(state: State<'_, AppState>) -> Option<Batch> {
    state.running.lock().as_ref().map(|r| r.batch.clone())
}

// ── Logs ─────────────────────────────────────────────────────────────────

/// A log's text. Only files inside the logs folder can be read.
#[tauri::command(rename_all = "camelCase")]
fn read_log(path: String) -> CmdResult<String> {
    let dir = settings::logs_dir().canonicalize()?;
    let p = Path::new(&path).canonicalize()?;
    if !p.starts_with(&dir) || p.extension().is_none_or(|e| e != "log") {
        return Err(Error::Other("not a JG Reboots log".into()));
    }
    Ok(std::fs::read_to_string(p)?)
}

#[tauri::command(rename_all = "camelCase")]
fn open_logs_folder(app: AppHandle) -> CmdResult<()> {
    let dir = settings::logs_dir();
    std::fs::create_dir_all(&dir)?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| Error::Other(e.to_string()))
}

/// Opens an app's web page or download link. Only URLs that are in the catalog.
#[tauri::command(rename_all = "camelCase")]
fn open_app_url(app: AppHandle, state: State<'_, AppState>, url: String) -> CmdResult<()> {
    let known = state.catalog.apps.iter().any(|a| a.homepage == url || matches!(&a.source, Source::Link { url: u } if *u == url));
    if !known || !url.starts_with("https://") {
        return Err(Error::Other("unknown link".into()));
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| Error::Other(e.to_string()))
}

// ── Settings and system ──────────────────────────────────────────────────

#[tauri::command(rename_all = "camelCase")]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().clone()
}

#[tauri::command(rename_all = "camelCase")]
fn set_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<Settings> {
    let s = settings.sanitized();
    settings::save(&s)?;
    *state.settings.lock() = s.clone();
    Ok(s)
}

#[tauri::command(rename_all = "camelCase")]
fn system_info(state: State<'_, AppState>) -> serde_json::Value {
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    serde_json::json!({
        "os": os,
        "version": env!("CARGO_PKG_VERSION"),
        "mica": *state.mica.lock(),
        "locale": sys_locale::get_locale(),
        "logsDir": settings::logs_dir(),
    })
}

fn focus(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn run() {
    let catalog = Arc::new(Catalog::bundled().expect("the bundled catalog is validated by the tests"));
    let (profiles, warning) = ProfileStore::open(&settings::profiles_path());

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| focus(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            catalog,
            profiles: Mutex::new(profiles),
            profiles_warning: Mutex::new(warning),
            settings: Mutex::new(settings::load()),
            running: Arc::new(Mutex::new(None)),
            next_batch: AtomicU64::new(0),
            mica: Mutex::new(false),
        })
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                #[cfg(windows)]
                {
                    // Mica on Windows 11; Windows 10 keeps an opaque window.
                    let ok = window_vibrancy::apply_mica(&window, None).is_ok();
                    *app.state::<AppState>().mica.lock() = ok;
                }
                let _ = window.show();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_catalog,
            detect_installed,
            winget_info,
            list_profiles,
            save_profile,
            delete_profile,
            export_profile,
            import_profile,
            start_batch,
            cancel_batch,
            current_batch,
            read_log,
            open_logs_folder,
            open_app_url,
            get_settings,
            set_settings,
            system_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running JG Reboots");
}
