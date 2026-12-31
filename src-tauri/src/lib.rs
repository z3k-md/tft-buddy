//! TFT Buddy: the team planner over TFT. A floating button and a chord open the planner panel over
//! the game, and the overlay frames the shop cards of the followed plan. With no game the app lives
//! in the tray, whose menu opens the planner on the desk. docs/compliance.md lists the rules it
//! keeps.

mod commands;
mod data;
mod dev;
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

use buddy_gamestate::bench;
use buddy_set::{Catalog, SetPack};
use tauri::{AppHandle, Emitter, Manager, RunEvent};

use crate::data::art::{ART_EVENT, ArtCache};
use crate::data::setpack::SetPacks;
use crate::data::{gamedata, setpack, stats};
use crate::dev::{panel_shots, perf, star_log};
use crate::live::gamestate::ScreenReader;
use crate::live::service::Service;
use crate::live::{gamestate, live_match};
use crate::planner::{Planner, ShopFeed};
use crate::settings::{SETTINGS_FILE, Settings};
use crate::status::{STATUS_EVENT, Shared};
use crate::windows::{collab_badge, follow, hotkey, panel, stats_window, strip};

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
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::get_settings,
            commands::set_settings,
            commands::set_shop_marks,
            commands::quit,
            hotkey::planner_chord_recording,
            setpack::art_manifest,
            gamedata::planner_gamedata,
            planner::commands::planner_state,
            planner::commands::planner_edit,
            planner::commands::planner_catalog,
            planner::commands::planner_arrange,
            planner::commands::planner_close,
            planner::commands::planner_toggle,
            planner::commands::planner_reset_spot,
            planner::commands::planner_collab,
            planner::commands::planner_collab_pick,
            planner::commands::planner_done_list,
            planner::commands::planner_done,
            planner::commands::planner_board,
            planner::commands::planner_snapshot,
            stats::stats_overview,
            stats::stats_builds,
            stats::stats_finishes,
            stats::stats_explore,
            stats::stats_table,
            stats::stats_fit,
            stats::stats_breakdown,
            stats::stats_emblem_split,
            stats_window::stats_collapse,
            strip::strip_resize,
            collab_badge::collab_badge,
            collab_badge::collab_card,
            panel_shots::panel_changed,
            perf::perf_ui,
            updates::update_check,
            updates::update_install,
        ]);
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
            perf::stop();
            log::info!("TFT Buddy stopped");
        }
    });
}

fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let config_dir = app.path().app_config_dir()?;
    let settings_path = config_dir.join(SETTINGS_FILE);
    let settings = Settings::load(&settings_path);
    log::info!("settings from {}: {settings:?}", settings_path.display());

    let data_dir = data_dir(app);
    let shared = Arc::new(Shared::new(settings, settings_path));
    app.manage(shared.clone());
    // Early, so trouble further on doesn't keep a fix from arriving.
    let cache_dir = app.path().app_cache_dir()?;
    updates::start(app.clone(), shared.clone(), &cache_dir);
    startup::first_run(app, &shared);

    // The set pack and its icons: the bundled catalog or the cache at once, then the server's
    // newer pack when it can be reached.
    let art_app = app.clone();
    let art = Arc::new(ArtCache::new(cache_dir.join("art"), move || {
        let _ = art_app.emit(ART_EVENT, ());
    }));
    let setpacks = SetPacks::load(&cache_dir, SetPack::bundled(), art);
    app.manage(setpacks.clone());
    setpack::refresh_from(&setpacks, &shared.settings().server);

    // The planner: its catalog is the pack in use at start (a newer one applies next start).
    let catalog = Arc::new(Catalog::from_setpack(&setpacks.pack()));
    // The game's tooltip text for the catalog's set: cached or bundled now, the live patch's
    // when it downloads.
    let gamedata = gamedata::GameDataStore::load(
        catalog.set,
        &cache_dir,
        data_dir
            .as_ref()
            .map(|d| d.join(gamedata::BUNDLED_FILE))
            .as_deref(),
    );
    gamedata.refresh_in_background(app.clone());
    app.manage(gamedata.clone());

    // The stats pack, from the same server: the cache now, the server's in the background.
    let stats_app = app.clone();
    let stats = stats::Stats::start(
        move || {
            let _ = stats_app.emit(stats::STATS_EVENT, ());
            collab_badge::stats_changed(&stats_app);
        },
        &cache_dir,
        catalog.clone(),
        &shared.settings().server,
    );
    app.manage(stats.clone());

    let star_log = gamestate::DEV.then(|| bench::collected().join(star_log::FILE));
    let planner = Planner::start(app.clone(), catalog, stats, &config_dir, star_log);
    app.manage(planner.clone());

    windows::create(app);
    tray::create(app)?;

    let match_on = {
        let planner = planner.clone();
        Box::new(move || planner.match_on())
    };
    let catalog = planner.catalog().clone();
    let reader = ScreenReader::start(shared.clone(), catalog, bench::dataset(), match_on)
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
    panel_shots::start(app.clone(), bench::collected().join(panel_shots::FOLDER));
    if let Some(reader) = reader {
        live_match::start(app, reader);
    }
    perf::start(
        app.clone(),
        shared.clone(),
        bench::collected().join(perf::FOLDER),
    );
    start_status_ticker(app.clone(), shared.clone())?;
    // A new install shows itself: with TFT closed there's only the tray icon to find.
    if !shared.settings().welcomed {
        panel::open(app);
    }
    Ok(())
}

/// The bundled data. Dev builds read the repo's `data` folder; installed builds read the
/// bundled resources. A missing folder is fine.
fn data_dir(app: &AppHandle) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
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
                    let _ = app.emit(STATUS_EVENT, &status);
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

    use super::*;
    use crate::windows::{button, overlay, ticks, update_toast};

    /// A window listening for a name nothing sends hears nothing and says nothing, so each event
    /// sent from here must have the name its listener in the UI has. (The `planner://` events are
    /// `buddy_planner::api`'s.)
    #[test]
    fn the_ui_listens_for_the_events_sent() {
        let bridge = include_str!("../../src/planner/contract/bridge.ts");
        for (event, listener) in [
            (ART_EVENT, include_str!("../../src/art/index.ts")),
            (STATUS_EVENT, include_str!("../../src/api.ts")),
            (gamedata::GAMEDATA_EVENT, bridge),
            (
                stats::STATS_EVENT,
                include_str!("../../src/planner/contract/statsTypes.ts"),
            ),
            (
                tray::SETTINGS_EVENT,
                include_str!("../../src/panel/PanelView.vue"),
            ),
            (ticks::EVENT, include_str!("../../src/ticks/ticks.ts")),
            (
                collab_badge::BADGE_EVENT,
                include_str!("../../src/collab/types.ts"),
            ),
            (
                collab_badge::CARD_EVENT,
                include_str!("../../src/collab/types.ts"),
            ),
            (
                stats_window::EVENT,
                include_str!("../../src/stats/types.ts"),
            ),
            (
                update_toast::EVENT,
                include_str!("../../src/update/UpdateView.vue"),
            ),
            (perf::EVENT, include_str!("../../src/perf.ts")),
        ] {
            assert!(
                listener.contains(&format!("'{event}'")),
                "nothing in the UI listens for {event}"
            );
        }
    }

    /// The command names between `start` and the closing `]` of the first list after it.
    fn names(source: &str, start: &str) -> Vec<String> {
        let at = source.find(start).expect(start) + start.len();
        let list = &source[at..at + source[at..].find(']').expect("list end")];
        list.split(',')
            .map(|s| s.trim().trim_matches('"'))
            .map(|s| s.rsplit("::").next().unwrap_or(s).to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// Tauri refuses a command a window isn't granted, and the UI reads a refusal as "nothing
    /// there", so a new command must be in build.rs's manifest and granted to each window that
    /// calls it, named here. The lists are kept by hand, not read from the UI: a window that starts
    /// calling a command it isn't listed for still passes, as does one that stopped calling one.
    #[test]
    fn each_window_is_granted_the_commands_it_calls_and_no_others() {
        let windows: [(&str, &str, &[&str]); 8] = [
            (
                overlay::LABEL,
                include_str!("../capabilities/overlay.json"),
                &["art_manifest"],
            ),
            (
                collab_badge::LABEL,
                include_str!("../capabilities/collab.json"),
                &["art_manifest", "collab_badge", "collab_card"],
            ),
            (
                strip::LABEL,
                include_str!("../capabilities/strip.json"),
                &["art_manifest", "strip_resize", "planner_done"],
            ),
            (
                ticks::LABEL,
                include_str!("../capabilities/ticks.json"),
                &["planner_done"],
            ),
            (
                stats_window::LABEL,
                include_str!("../capabilities/stats.json"),
                &["planner_collab", "stats_collapse"],
            ),
            (
                update_toast::LABEL,
                include_str!("../capabilities/update.json"),
                &[],
            ),
            (
                button::LABEL,
                include_str!("../capabilities/button.json"),
                &["get_status", "planner_toggle", "set_shop_marks"],
            ),
            (
                panel::LABEL,
                include_str!("../capabilities/panel.json"),
                &[
                    "get_status",
                    "get_settings",
                    "set_settings",
                    "set_shop_marks",
                    "quit",
                    "update_check",
                    "update_install",
                    "panel_changed",
                    "planner_chord_recording",
                    "art_manifest",
                    "planner_gamedata",
                    "planner_state",
                    "planner_edit",
                    "planner_catalog",
                    "planner_arrange",
                    "planner_close",
                    "planner_reset_spot",
                    "planner_collab",
                    "planner_collab_pick",
                    "planner_done_list",
                    "planner_done",
                    "planner_board",
                    "planner_snapshot",
                    "stats_overview",
                    "stats_builds",
                    "stats_finishes",
                    "stats_explore",
                    "stats_table",
                    "stats_fit",
                    "stats_breakdown",
                    "stats_emblem_split",
                ],
            ),
        ];
        let mut called = BTreeSet::new();
        for (label, capability, calls) in windows {
            let capability: serde_json::Value = serde_json::from_str(capability).unwrap();
            assert_eq!(capability["windows"], serde_json::json!([label]));
            let granted: BTreeSet<String> = capability["permissions"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|p| p.as_str()?.strip_prefix("allow-"))
                .map(|name| name.replace('-', "_"))
                .collect();
            // Every window sends what it timed.
            let calls: BTreeSet<String> = calls
                .iter()
                .chain(&["perf_ui"])
                .map(|&c| c.into())
                .collect();
            assert_eq!(granted, calls, "the {label} window's grants");
            called.extend(calls);
        }

        let set = |names: Vec<String>| names.into_iter().collect::<BTreeSet<_>>();
        let handlers = set(names(include_str!("lib.rs"), "generate_handler!["));
        let manifest = set(names(include_str!("../build.rs"), ".commands(&["));
        assert_eq!(
            handlers, called,
            "the commands, and those some window calls"
        );
        assert_eq!(handlers, manifest, "the commands, and build.rs's manifest");
    }
}
