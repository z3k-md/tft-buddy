//! Updates from the repo's releases, by way of TFT Buddy's site, with nothing for the player to do. Every hour the app
//! asks for a newer version and downloads it (the plugin checks its signature). It installs
//! once TFT and the planner have been closed for a moment: the installer runs unseen, replaces the
//! app and starts it again in the tray.
//!
//! An installer that fails starts the old version again, which would find the same update and
//! loop. So each attempt is written down first ([`Attempt`]), and one version is tried only every
//! [`RETRY_AFTER`].

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::planner::Planner;
use crate::status::{Shared, now_ms};
use crate::{threads, windows};

/// Dev builds never update: they'd replace themselves with a release.
const ENABLED: bool = !cfg!(debug_assertions);
const FIRST_CHECK: Duration = Duration::from_secs(5);
const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);
/// After a failed check: Windows starts the app before the network is up.
const CHECK_AGAIN: Duration = Duration::from_secs(5 * 60);
/// How often a downloaded update looks for its moment.
const TICK: Duration = Duration::from_secs(2);
/// TFT and the planner stay closed this long before an install, so one never lands on a game
/// window that is only being replaced.
const IDLE_FOR: Duration = Duration::from_secs(10);
const RETRY_AFTER: Duration = Duration::from_secs(6 * 60 * 60);
/// Covers the check and the download; a stalled one would end the checks for good.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
const ATTEMPT_FILE: &str = "update.json";

/// The last install started.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Attempt {
    version: String,
    t_ms: u64,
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

fn run(app: &AppHandle, shared: &Shared, attempts: &Path) {
    let mut ready: Option<Downloaded> = None;
    let mut next_check = Instant::now() + FIRST_CHECK;
    let mut idle_since = Instant::now();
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
        if shared.game().is_some() || windows::panel_open() {
            idle_since = Instant::now();
        }
        let Some(downloaded) = &ready else { continue };
        let last = buddy_link::files::read_json::<Attempt>(attempts, "the last update attempt");
        let version = &downloaded.update.version;
        if idle_since.elapsed() < IDLE_FOR || !may_try(version, last.as_ref(), now_ms()) {
            continue;
        }
        let attempt = Attempt {
            version: version.clone(),
            t_ms: now_ms(),
        };
        // Without the note a failing installer could loop, so no note, no install.
        if let Err(e) = write(attempts, &attempt) {
            log::warn!("update {version} dropped until the next check: couldn't note the try: {e}");
            ready = None;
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

fn write(path: &Path, attempt: &Attempt) -> std::io::Result<()> {
    buddy_link::write_atomic(path, &serde_json::to_vec(attempt)?)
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
        };
        assert!(may_try("0.2.0", None, 1_000));
        assert!(!may_try("0.2.0", Some(&last), 1_000 + retry - 1));
        assert!(may_try("0.2.0", Some(&last), 1_000 + retry));
        // The fix for a broken installer is the next version, which goes at once.
        assert!(may_try("0.2.1", Some(&last), 1_001));
    }
}
