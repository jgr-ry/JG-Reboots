//! Updates: JG Reboots asks GitHub which is the latest release of its own
//! repository, downloads that release's installer, checks it (`release.rs`) and
//! hands over to it (JG Reboots exits, the installer reopens it).

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use parking_lot::Mutex;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    release::{self, Update},
    AppState,
};

const REPO: &str = "jgr-ry/JG-Reboots";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const USER_AGENT: &str = concat!("JG-Reboots/", env!("CARGO_PKG_VERSION"));

/// Windows (the installer replaces the app). Elsewhere, the package manager.
fn self_updating() -> bool {
    cfg!(windows)
}

fn folder() -> std::path::PathBuf {
    std::env::temp_dir().join("jg-reboots-update")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatesInfo {
    pub current: &'static str,
    pub supported: bool,
}

#[tauri::command]
pub fn update_info() -> UpdatesInfo {
    UpdatesInfo { current: CURRENT, supported: self_updating() }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    version: String,
    notes: Option<String>,
    date: Option<String>,
}

static FOUND: Mutex<Option<Update>> = Mutex::new(None);
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static INSTALLING: AtomicBool = AtomicBool::new(false);

struct Installing;
impl Drop for Installing {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Progress {
    Downloading { done: u64, total: Option<u64> },
    Installing,
}

async fn check(app: &AppHandle) -> Result<Option<Available>, String> {
    if !self_updating() {
        return Err("unsupported".into());
    }
    let lang = crate::lang(&app.state::<AppState>().settings.lock().language);
    let found =
        tauri::async_runtime::spawn_blocking(move || release::newer(release::latest(REPO, USER_AGENT)?, REPO, CURRENT, &lang)).await.map_err(|_| "server".to_string())??;
    let available = found.as_ref().map(|u| Available { version: u.version.to_string(), notes: u.notes.clone(), date: u.date.clone() });
    *FOUND.lock() = found;
    Ok(available)
}

/// Apps being installed, tweaks being applied: the installer closes the app at
/// once and would cut them off half way.
fn working(app: &AppHandle) -> bool {
    app.state::<AppState>().running.lock().as_ref().is_some_and(|r| r.batch.state == jgrcore::queue::BatchState::Running)
}

/// Settings › Updates › "Buscar actualizaciones".
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Available>, String> {
    if INSTALLING.load(Ordering::Relaxed) {
        return Err("busy".into());
    }
    let _busy = BUSY.lock().await;
    check(&app).await
}

/// Downloads the version found, checks it and starts its installer. Progress
/// goes out as `app://update-progress`. Only comes back when it could not.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let _busy = BUSY.try_lock().map_err(|_| "busy".to_string())?;
    if working(&app) {
        return Err("jobsRunning".into());
    }
    let update = FOUND.lock().clone().ok_or_else(|| "noUpdate".to_string())?;
    INSTALLING.store(true, Ordering::Relaxed);
    let _done = Installing;
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut told: Option<std::time::Instant> = None;
        let path = release::download(&update, &folder(), USER_AGENT, |done, total| {
            if done >= total || told.is_none_or(|t| t.elapsed() >= Duration::from_millis(120)) {
                told = Some(std::time::Instant::now());
                let _ = handle.emit("app://update-progress", Progress::Downloading { done, total: Some(total) });
            }
        })?;
        // The download takes a while: something may have started meanwhile.
        if working(&handle) {
            return Err("jobsRunning");
        }
        let _ = handle.emit("app://update-progress", Progress::Installing);
        if !release::still_good(&update, &path) {
            return Err("corrupt");
        }
        // Only a progress bar, over the installed copy, and it opens the app again.
        std::process::Command::new(&path).args(["/P", "/UPDATE", "/R"]).current_dir(std::env::temp_dir()).spawn().map_err(|_| "install")?;
        handle.exit(0);
        Ok(())
    })
    .await
    .map_err(|_| "install".to_string())?
    .map_err(str::to_string)
}

/// A quiet look a little after start and every 6 hours (wall clock, so a PC
/// that slept looks when it wakes). A new version is announced once.
pub fn start(app: &AppHandle) {
    // The installer of the last update, already used.
    std::thread::spawn(|| std::fs::remove_dir_all(folder()));
    if !self_updating() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(40)).await;
        let mut last: Option<std::time::SystemTime> = None;
        let mut told: Option<String> = None;
        loop {
            let due = last.is_none_or(|t| t.elapsed().map_or(true, |e| e >= Duration::from_secs(6 * 3600)));
            let wanted = app.state::<AppState>().settings.lock().check_updates;
            if due && wanted {
                if let Ok(_busy) = BUSY.try_lock() {
                    match check(&app).await {
                        Ok(found) => {
                            last = Some(std::time::SystemTime::now());
                            if let Some(found) = found {
                                if told.as_deref() != Some(found.version.as_str()) {
                                    let _ = app.emit("app://update-available", json!({ "version": found.version, "notes": found.notes }));
                                    told = Some(found.version.clone());
                                }
                            }
                        }
                        // No connection yet (Wi-Fi coming up): try again soon.
                        Err(e) if e == "network" => last = None,
                        Err(_) => last = Some(std::time::SystemTime::now()),
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(10 * 60)).await;
        }
    });
}
