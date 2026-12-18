//! JG Reboots desktop shell: Tauri commands over the `jgrcore` engine.
//! The contract with the UI is in docs/API.md.

mod commands;
mod runner;
mod settings;
mod updates;

use std::{
    path::{Path, PathBuf},
    sync::{atomic::AtomicU64, Arc},
};

use jgrcore::{
    backup::ConfigCatalog,
    cache::Cache,
    history::HistoryStore,
    inventory::Inventory,
    profile::ProfileStore,
    queue::{Batch, CancelToken},
    recipes::RecipeStore,
    scripts::ScriptStore,
    tweaks::{TweakCatalog, TweakStore},
    Catalog, Error,
};
use parking_lot::Mutex;
use settings::Settings;
use tauri::{AppHandle, Manager};

pub(crate) type CmdResult<T> = Result<T, Error>;

pub struct Running {
    pub batch: Batch,
    pub cancel: CancelToken,
}

pub struct AppState {
    pub catalog: Arc<Catalog>,
    pub tweaks: Arc<TweakCatalog>,
    pub bloat: Arc<jgrcore::programs::BloatCatalog>,
    pub maintenance: Arc<jgrcore::maintenance::MaintenanceCatalog>,
    pub configs: Arc<ConfigCatalog>,
    pub profiles: Mutex<ProfileStore>,
    pub recipes: Mutex<RecipeStore>,
    pub scripts: Mutex<ScriptStore>,
    pub history: Mutex<HistoryStore>,
    pub tweak_store: Arc<Mutex<TweakStore>>,
    pub cache: Arc<Mutex<Cache>>,
    /// Problem found opening profiles.json, shown once by the UI.
    pub profiles_warning: Mutex<Option<String>>,
    pub settings: Mutex<Settings>,
    pub running: Arc<Mutex<Option<Running>>>,
    pub next_batch: AtomicU64,
    pub mica: Mutex<bool>,
    pub inventory: Mutex<Option<Inventory>>,
    /// The last health reading: as the user, and as administrator when it was asked for.
    pub health: Arc<Mutex<(Option<serde_json::Value>, Option<serde_json::Value>)>>,
    /// Where installed catalog apps are, as last found.
    pub locations: Arc<Mutex<std::collections::HashMap<String, jgrcore::locate::AppLocation>>>,
    /// Started with --resume (after a restart).
    pub resume: bool,
    /// Icon lookups in flight.
    pub icons_busy: Mutex<std::collections::HashSet<String>>,
}

pub(crate) fn winget_path() -> PathBuf {
    PathBuf::from("winget")
}

/// "es" or "en" from the language setting.
pub(crate) fn lang(setting: &str) -> String {
    match setting {
        "es" | "en" => setting.to_string(),
        _ => {
            let l = sys_locale::get_locale().unwrap_or_default().to_ascii_lowercase();
            if ["es", "ca", "gl", "eu"].iter().any(|p| l.starts_with(p)) { "es" } else { "en" }.to_string()
        }
    }
}

/// Only files inside our own data folder may be opened or read by path from the UI.
pub(crate) fn inside(dir: &Path, path: &str) -> CmdResult<PathBuf> {
    let d = dir.canonicalize()?;
    let p = Path::new(path).canonicalize()?;
    if p.starts_with(&d) {
        Ok(p)
    } else {
        Err(Error::Other("not a JG Reboots file".into()))
    }
}

fn focus(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    // Admin work runs in a second, elevated copy of the program (see jgrcore::elevated).
    if let Some(i) = args.iter().position(|a| a == "--elevated") {
        let code = match (args.get(i + 1), args.get(i + 2), args.get(i + 3)) {
            (Some(job), Some(result), Some(hash)) => jgrcore::elevated::main_elevated(Path::new(job), Path::new(result), hash),
            _ => 2,
        };
        std::process::exit(code);
    }
    let resume = args.iter().any(|a| a == "--resume");

    let catalog = Arc::new(Catalog::bundled().expect("the bundled catalog is validated by the tests"));
    let tweaks = Arc::new(TweakCatalog::bundled().expect("the bundled tweaks are validated by the tests"));
    let bloat = Arc::new(jgrcore::programs::BloatCatalog::bundled().expect("the bundled bloat list is validated by the tests"));
    let maintenance = Arc::new(jgrcore::maintenance::MaintenanceCatalog::bundled().expect("the bundled maintenance list is validated by the tests"));
    let configs = Arc::new(ConfigCatalog::bundled().expect("the bundled configs are validated by the tests"));
    let (profiles, warning) = ProfileStore::open(&settings::sub("profiles.json"));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| focus(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState {
            catalog,
            tweaks,
            bloat,
            maintenance,
            configs,
            profiles: Mutex::new(profiles),
            recipes: Mutex::new(RecipeStore::open(settings::sub("recipes.json"))),
            scripts: Mutex::new(ScriptStore::open(settings::sub("scripts.json"))),
            history: Mutex::new(HistoryStore::open(settings::sub("history.json"))),
            tweak_store: Arc::new(Mutex::new(TweakStore::open(settings::sub("tweaks-state.json")))),
            cache: Arc::new(Mutex::new(Cache::open(settings::cache_dir()))),
            profiles_warning: Mutex::new(warning),
            settings: Mutex::new(settings::load()),
            running: Arc::new(Mutex::new(None)),
            next_batch: AtomicU64::new(0),
            mica: Mutex::new(false),
            inventory: Mutex::new(None),
            health: Default::default(),
            locations: Default::default(),
            resume,
            icons_busy: Mutex::new(Default::default()),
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
            updates::start(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_catalog,
            commands::theme_status,
            commands::apply_theme,
            commands::find_cursor_packs,
            commands::apply_cursor_pack,
            commands::detect_installed,
            commands::winget_info,
            commands::system_info,
            commands::app_icons,
            commands::list_profiles,
            commands::save_profile,
            commands::delete_profile,
            commands::export_profile,
            commands::import_file,
            commands::start_batch,
            commands::start_steps,
            commands::start_recipe,
            commands::cancel_batch,
            commands::current_batch,
            commands::pending_info,
            commands::resume_pending,
            commands::discard_pending,
            commands::reboot_now,
            commands::get_tweaks,
            commands::apply_tweaks,
            commands::restart_explorer,
            commands::get_inventory,
            commands::open_system_page,
            commands::cleanup_info,
            commands::get_bloat,
            commands::get_maintenance,
            commands::measure_maintenance,
            commands::get_power,
            commands::set_power_plan,
            commands::add_power_plan,
            commands::set_hibernation,
            commands::list_startup,
            commands::set_startup,
            commands::get_health,
            commands::get_health_admin,
            commands::locate_apps,
            commands::open_app,
            commands::reveal_app,
            commands::app_desktop_shortcut,
            commands::list_scripts,
            commands::save_script,
            commands::delete_script,
            commands::list_recipes,
            commands::save_recipe,
            commands::delete_recipe,
            commands::export_recipe,
            commands::backup_info,
            commands::create_backup,
            commands::read_backup,
            commands::restore_backup,
            commands::list_history,
            commands::forget_computer,
            commands::open_data_file,
            commands::cache_info,
            commands::cache_remove,
            commands::cache_clear,
            commands::run_diagnostics,
            commands::repair_winget_sources,
            commands::export_diagnostics,
            commands::portable_info,
            commands::make_portable,
            commands::read_log,
            commands::list_logs,
            commands::open_folder,
            commands::open_app_url,
            commands::get_settings,
            commands::set_settings,
            updates::update_info,
            updates::update_check,
            updates::update_install,
        ])
        .run(tauri::generate_context!())
        .expect("error while running JG Reboots");
}
