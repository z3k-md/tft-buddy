//! TFT Buddy: the team planner over TFT. A floating button and a chord open the planner panel over
//! the game, and the overlay frames the shop cards of the followed plan. With no game the app lives
//! in the tray, whose menu opens the planner on the desk. docs/compliance.md lists the rules it
//! keeps.

#[macro_use]
mod command_list;
mod commands;
#[cfg(test)]
mod contract;
mod data;
mod dev;
mod events;
mod latest;
mod live;
mod locks;
mod logger;
mod planner;
mod playing;
mod settings;
mod startup;
mod status;
mod threads;
mod tray;
mod updates;
mod windows;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use buddy_gamestate::dataset;
use buddy_set::{Catalog, SetPack};
use tauri::{AppHandle, Manager, RunEvent};

use crate::data::art::ArtCache;
use crate::data::setpack::SetPacks;
use crate::data::stats::{Stats, commands as stats_commands};
use crate::data::{gamedata, setpack};
use crate::dev::perf::page_times;
use crate::dev::{panel_shots, star_log};
use crate::live::live_match;
use crate::live::screen_reader::ScreenReader;
use crate::live::service::Service;
use crate::planner::{Planner, ShopFeed, commands as planner_commands};
use crate::settings::{SETTINGS_FILE, SettingsStore};
use crate::status::Shared;
use crate::windows::{collab_badge, debug_panel, follow, hotkey, panel, strip};

/// Dev builds record what they do (`dev`) and leave the player's install alone.
const DEV: bool = cfg!(debug_assertions);

/// How often the status goes out to the windows.
const STATUS_TICK: Duration = Duration::from_secs(1);

pub fn run() {
    logger::init();
    let builder = tauri::Builder::default()
        // First, as the plugin asks: a second copy (dev or installed, which share plans.json)
        // exits at once, and this one opens the planner instead.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            log::info!("another copy started: opening the planner");
            panel::open(app);
        }))
        // The planner chord, registered from Rust only while TFT or the panel is in front. The
        // windows get no permission to use it.
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        // Both used from Rust alone: no window is granted them.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .setup(|app| {
            // It lives in the menu bar, with no Dock icon, and never takes the front from TFT.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            setup(app.handle())?;
            Ok(())
        })
        .invoke_handler(with_commands!(tauri::generate_handler));
    let app = match builder.build(tauri::generate_context!()) {
        Ok(app) => app,
        Err(e) => {
            log::error!("couldn't start: {e}");
            return;
        }
    };
    #[cfg(target_os = "macos")]
    windows::native_window::never_activate();
    app.run(|app, event| {
        // Opened again while it runs, which on a Mac starts no second copy.
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen { .. } = event {
            panel::open(app);
        }
        if let RunEvent::Exit = event {
            if let Some(planner) = app.try_state::<Arc<Planner>>() {
                planner.flush();
            }
            if let Some(service) = app.try_state::<Service>() {
                service.shutdown(Duration::from_secs(5));
            }
            buddy_perf::stop();
            log::info!("TFT Buddy stopped");
        }
    });
}

fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let config_dir = app.path().app_config_dir()?;
    let settings = SettingsStore::open(config_dir.join(SETTINGS_FILE));
    log::info!("settings in {}: {:?}", config_dir.display(), settings.get());

    let shared = Arc::new(Shared::new(settings));
    app.manage(shared.clone());
    // Early, so trouble further on doesn't keep a fix from arriving.
    let cache_dir = app.path().app_cache_dir()?;
    updates::start(app.clone(), shared.clone(), &cache_dir);
    startup::first_run(app, &shared.settings);

    // The set pack and its icons: the bundled catalog or the cache at once, then the server's
    // newer pack when it can be reached.
    let art_app = app.clone();
    let art = Arc::new(ArtCache::new(cache_dir.join("art"), move || {
        events::ART.send(&art_app, &());
    }));
    let setpacks = SetPacks::load(&cache_dir, SetPack::bundled(), art);
    app.manage(setpacks.clone());
    setpacks.refresh_from(&shared.settings.get().server);

    // The planner: its catalog is the pack in use at start (a newer one applies next start).
    let catalog = Arc::new(Catalog::from_setpack(&setpacks.pack()));
    // The game's tooltip text for the catalog's set: cached or bundled now, the live patch's
    // when it downloads.
    let gamedata = gamedata::GameDataStore::load(
        catalog.set,
        &cache_dir,
        bundled_data(app)
            .map(|data| data.join(gamedata::BUNDLED_FILE))
            .as_deref(),
    );
    let gamedata_app = app.clone();
    gamedata.refresh_in_background(move || {
        events::GAMEDATA.send(&gamedata_app, &());
    });
    app.manage(gamedata.clone());

    // The stats pack, from the same server: the cache now, the server's in the background.
    let stats_app = app.clone();
    let stats = Stats::start(
        move || {
            events::STATS.send(&stats_app, &());
            collab_badge::stats_changed(&stats_app);
        },
        &cache_dir,
        catalog.clone(),
        &shared.settings.get().server,
    );
    app.manage(stats.clone());

    let star_log = dataset::collected()
        .filter(|_| DEV)
        .map(|dir| dir.join(star_log::FILE));
    let planner = Planner::start(app.clone(), catalog, stats, &config_dir, star_log);
    app.manage(planner.clone());

    windows::create(app);
    tray::create(app)?;

    let match_on = {
        let planner = planner.clone();
        Box::new(move || planner.match_on())
    };
    let catalog = planner.catalog().clone();
    let reader = ScreenReader::start(shared.clone(), catalog, dataset::root(), match_on)
        .map(Arc::new)
        .inspect_err(|e| shared.error(format!("couldn't start the game-state reader: {e}")))
        .ok();
    let feed = ShopFeed::new(planner, shared.clone());
    match Service::start(shared.clone(), feed, reader.clone()) {
        Ok(service) => {
            app.manage(service);
        }
        Err(e) => shared.error(format!("couldn't start the capture service: {e}")),
    }
    follow::start(app.clone(), shared.clone())?;
    if let Some(reader) = reader {
        live_match::start(app, reader);
    }
    if DEV {
        dev::start(app, &shared);
    }
    start_status_ticker(app.clone(), shared.clone())?;
    // A new install shows itself: with TFT closed there's only the tray icon to find.
    if !shared.settings.get().welcomed {
        panel::open(app);
    }
    Ok(())
}

/// The bundled data. Dev builds read the repo's `data` folder; installed builds read the
/// bundled resources. A missing folder is fine.
fn bundled_data(app: &AppHandle) -> Option<PathBuf> {
    if DEV {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .map(|repo| repo.join("data"))
    } else {
        app.path().resource_dir().ok().map(|dir| dir.join("data"))
    }
}

/// Sends `status` to every window once a second.
fn start_status_ticker(app: AppHandle, shared: Arc<Shared>) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("buddy-status".into())
        .spawn(move || {
            loop {
                {
                    let _span = buddy_perf::span("status");
                    let status = shared.status();
                    events::STATUS.send(&app, &status);
                    tray::update(&app, &status);
                }
                std::thread::sleep(STATUS_TICK);
            }
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    /// Tauri refuses a command its window isn't granted, and the UI reads a refusal as "nothing
    /// there".
    #[test]
    fn every_command_is_granted_to_some_window() {
        let mut granted = BTreeSet::new();
        for file in std::fs::read_dir("capabilities").unwrap() {
            let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
            let capability: serde_json::Value = serde_json::from_str(&text).unwrap();
            let permissions = capability["permissions"].as_array().unwrap().iter();
            granted.extend(permissions.filter_map(|p| {
                let name = p.as_str()?.strip_prefix("allow-")?;
                Some(name.replace('-', "_"))
            }));
        }
        macro_rules! names {
            ($($module:ident::$command:ident,)+) => { [$(stringify!($command)),+] };
        }
        for command in with_commands!(names) {
            assert!(granted.contains(command), "no window may call {command}");
        }
    }
}
