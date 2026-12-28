//! Updates from the repo's releases, by way of TFT Buddy's site, with nothing for the player to do.
//! Every quarter of an hour the app asks for a newer version and downloads it (the plugin checks
//! its signature). It installs as soon as the player isn't in a game (`playing.rs`): a card counts
//! down (`update_toast.rs`), then the installer runs unseen, replaces the app and starts it again in
//! the tray. A planner that was open opens again.
//!
//! An installer that fails starts the old version again, which would find the same update and
//! loop. So each attempt is written down first ([`Attempt`]), and one version is tried only every
//! [`RETRY_AFTER`].

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use buddy_link::write_json;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::planner::Planner;
use crate::status::{Shared, now_ms};
use crate::windows::PanelOn;
use crate::{threads, update_toast, windows};

/// Dev builds never update: they'd replace themselves with a release.
const ENABLED: bool = !cfg!(debug_assertions);
const FIRST_CHECK: Duration = Duration::from_secs(5);
const CHECK_EVERY: Duration = Duration::from_secs(15 * 60);
/// After a failed check: Windows starts the app before the network is up.
const CHECK_AGAIN: Duration = Duration::from_secs(5 * 60);
/// How often a downloaded update looks for its moment.
const TICK: Duration = Duration::from_secs(2);
const RETRY_AFTER: Duration = Duration::from_secs(6 * 60 * 60);
/// Covers the check and the download; a stalled one would end the checks for good.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
const ATTEMPT_FILE: &str = "update.json";
/// An app started this soon after an attempt was started by the installer.
const RESTARTED_WITHIN: Duration = Duration::from_secs(60);
/// How long the planner may take to be ready to open again.
const REOPEN_WITHIN: Duration = Duration::from_secs(5);

/// The last install started.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Attempt {
    version: String,
    t_ms: u64,
    /// The planner was open, and opens again in the app the installer starts.
    #[serde(default)]
    reopen: Option<PanelOn>,
}

/// Where the planner opens again, in an app started at `now_ms`.
fn to_reopen(last: Option<&Attempt>, now_ms: u64) -> Option<PanelOn> {
    last.filter(|a| now_ms.saturating_sub(a.t_ms) < RESTARTED_WITHIN.as_millis() as u64)?
        .reopen
}

/// Whether `version` may be installed now, after the `last` attempt.
fn may_try(version: &str, last: Option<&Attempt>, now_ms: u64) -> bool {
    last.is_none_or(|a| {
        a.version != version || now_ms.saturating_sub(a.t_ms) >= RETRY_AFTER.as_millis() as u64
    })
}

struct Downloaded {
    update: Update,
    installer: Vec<u8>,
}

/// Starts the checks, on their own thread for the life of the app.
pub fn start(app: AppHandle, shared: Arc<Shared>, cache_dir: &Path) {
    if !ENABLED {
        return;
    }
    let attempts = cache_dir.join(ATTEMPT_FILE);
    threads::spawn("buddy-updates", "the update checks", move || {
        run(&app, &shared, &attempts)
    });
}

fn last_attempt(attempts: &Path) -> Option<Attempt> {
    buddy_link::files::read_json(attempts, "the last update attempt")
}

/// Opens the planner again after an update.
fn reopen_panel(app: &AppHandle, shared: &Shared, on: PanelOn) {
    let give_up = Instant::now() + REOPEN_WITHIN;
    while !windows::panel_ready(shared, on) {
        if Instant::now() >= give_up {
            log::warn!("the planner stays closed after the update");
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let opening = app.clone();
    let _ = app.run_on_main_thread(move || windows::open_panel(&opening));
}

/// Counts down to installing `version`, unless the player may be in a game or one starts
/// meanwhile. Returns whether it got to the end.
fn counted_down(app: &AppHandle, shared: &Shared, version: &str) -> bool {
    let in_game = || {
        let planner = app.try_state::<Arc<Planner>>();
        shared.may_be_in_game(planner.is_some_and(|p| p.match_on()))
    };
    !in_game() && update_toast::count_down(app, shared, version, in_game)
}

/// Dev builds: goes through an update to this same version, from waiting out a game to the end of
/// the countdown, and installs nothing.
#[tauri::command]
pub fn rehearse_update(app: AppHandle, shared: State<Arc<Shared>>) -> Result<(), String> {
    static REHEARSING: AtomicBool = AtomicBool::new(false);
    if ENABLED {
        return Err("only dev builds rehearse an update".into());
    }
    if REHEARSING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let shared = shared.inner().clone();
    let started = threads::spawn("buddy-rehearsal", "the update rehearsal", move || {
        let version = app.package_info().version.to_string();
        log::info!("update rehearsal: waiting until no game is on");
        shared.set_update(Some(version.clone()));
        while !counted_down(&app, &shared, &version) {
            std::thread::sleep(TICK);
        }
        log::info!("update rehearsal: this is where it would install");
        std::thread::sleep(TICK);
        update_toast::hide(&app);
        shared.set_update(None);
        REHEARSING.store(false, Ordering::SeqCst);
    });
    if !started {
        REHEARSING.store(false, Ordering::SeqCst);
    }
    Ok(())
}

fn run(app: &AppHandle, shared: &Shared, attempts: &Path) {
    if let Some(on) = to_reopen(last_attempt(attempts).as_ref(), now_ms()) {
        reopen_panel(app, shared, on);
    }
    let mut ready: Option<Downloaded> = None;
    let mut next_check = Instant::now() + FIRST_CHECK;
    loop {
        std::thread::sleep(TICK);
        if Instant::now() >= next_check {
            next_check = Instant::now() + CHECK_EVERY;
            let have = ready.as_ref().map(|d| d.update.version.clone());
            match tauri::async_runtime::block_on(fetch(app, have.as_deref())) {
                Ok(Some(downloaded)) => {
                    log::info!("update {} is downloaded", downloaded.update.version);
                    shared.set_update(Some(downloaded.update.version.clone()));
                    ready = Some(downloaded);
                }
                Ok(None) => {}
                Err(e) => {
                    log::warn!("update check: {e}");
                    next_check = Instant::now() + CHECK_AGAIN;
                }
            }
        }
        let Some(downloaded) = &ready else { continue };
        let version = &downloaded.update.version;
        if !may_try(version, last_attempt(attempts).as_ref(), now_ms())
            || !counted_down(app, shared, version)
        {
            continue;
        }
        let attempt = Attempt {
            version: version.clone(),
            t_ms: now_ms(),
            reopen: windows::hand_over_panel(),
        };
        // Without the note a failing installer could loop, so no note, no install.
        if let Err(e) = write_json(attempts, &attempt) {
            log::warn!("update {version} dropped until the next check: couldn't note the try: {e}");
            ready = None;
            update_toast::hide(app);
            continue;
        }
        log::info!("installing update {version}; TFT Buddy restarts itself");
        // On Windows this ends the process, unless the installer couldn't be started. A Mac's app
        // is swapped for the new one where it stands, and has to start it itself.
        match downloaded.update.install(&downloaded.installer) {
            Ok(()) if cfg!(target_os = "macos") => app.restart(),
            Ok(()) => {}
            Err(e) => log::error!("couldn't install update {version}: {e}"),
        }
        update_toast::hide(app);
    }
}

/// The newest version, downloaded and its signature checked, if it's newer than this one and than
/// the one already downloaded (`have`).
async fn fetch(
    app: &AppHandle,
    have: Option<&str>,
) -> Result<Option<Downloaded>, tauri_plugin_updater::Error> {
    let exiting = app.clone();
    let update = app
        .updater_builder()
        .timeout(REQUEST_TIMEOUT)
        // The process ends without Tauri's exit event, so the plans are written here.
        .on_before_exit(move || {
            if let Some(planner) = exiting.try_state::<Arc<Planner>>() {
                planner.flush();
            }
        })
        .build()?
        .check()
        .await?;
    let Some(update) = update.filter(|u| have != Some(u.version.as_str())) else {
        return Ok(None);
    };
    let installer = update.download(|_, _| {}, || {}).await?;
    Ok(Some(Downloaded { update, installer }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_install_isnt_repeated_in_a_loop() {
        let retry = RETRY_AFTER.as_millis() as u64;
        let last = Attempt {
            version: "0.2.0".into(),
            t_ms: 1_000,
            reopen: None,
        };
        assert!(may_try("0.2.0", None, 1_000));
        assert!(!may_try("0.2.0", Some(&last), 1_000 + retry - 1));
        assert!(may_try("0.2.0", Some(&last), 1_000 + retry));
        // The fix for a broken installer is the next version, which goes at once.
        assert!(may_try("0.2.1", Some(&last), 1_001));
    }

    #[test]
    fn the_planner_opens_again_only_in_the_app_the_installer_started() {
        // As the versions before this one wrote it.
        let closed: Attempt = serde_json::from_str(r#"{"version":"0.2.0","t_ms":1000}"#).unwrap();
        assert_eq!(to_reopen(Some(&closed), 1_000), None);
        let open = Attempt {
            reopen: Some(PanelOn::Game),
            ..closed
        };
        let soon = RESTARTED_WITHIN.as_millis() as u64;
        assert_eq!(to_reopen(Some(&open), 1_000 + soon - 1), open.reopen);
        assert_eq!(to_reopen(Some(&open), 1_000 + soon), None);
        assert_eq!(to_reopen(None, 1_000), None);
    }
}
