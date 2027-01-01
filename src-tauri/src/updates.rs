//! Updates from the repo's releases, by way of TFT Buddy's site, with nothing for the player to do.
//! Every quarter of an hour the app asks for a newer version and downloads it (the plugin checks
//! its signature). It installs as soon as the player isn't in a game (`playing`): a card counts
//! down ([`update_toast`]), then the installer runs unseen, replaces the app and starts it again in
//! the tray. A planner that was open opens again. From Settings the player can also check at once,
//! and install at once, in a game too.
//!
//! An installer that fails starts the old version again, which would find the same update and
//! loop. So each attempt is written down first ([`Attempts`]), and one version is tried only every
//! [`RETRY_AFTER`].

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use buddy_system::{now_ms, read_json, write_json};
use serde::{Deserialize, Serialize};
use tauri::async_runtime::{Sender, block_on, channel};
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::DEV;
use crate::planner::Planner;
use crate::status::Shared;
use crate::threads;
use crate::windows::panel::{self, Surface};
use crate::windows::update_toast;

const FIRST_CHECK: Duration = Duration::from_secs(5);
const CHECK_EVERY: Duration = Duration::from_secs(15 * 60);
/// After a failed check: Windows starts the app before the network is up.
const CHECK_AGAIN: Duration = Duration::from_secs(5 * 60);
/// How often a downloaded update looks for its moment.
const TICK: Duration = Duration::from_secs(2);
const RETRY_AFTER: Duration = Duration::from_secs(6 * 60 * 60);
/// How long a server may say nothing before it's given up: waited for, one that holds the line would
/// end the checks for good. The whole download has no limit, as a slow line may need many minutes.
const PATIENCE: Duration = Duration::from_secs(60);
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
    reopen: Option<Surface>,
}

/// The last [`Attempt`], and the file that tells the next start of it.
struct Attempts {
    path: PathBuf,
    last: Option<Attempt>,
}

impl Attempts {
    fn open(path: PathBuf) -> Self {
        let last = read_json(&path, "the last update attempt");
        Self { path, last }
    }

    /// Notes one. It counts here even if it couldn't be written.
    fn note(&mut self, attempt: Attempt) -> io::Result<()> {
        write_json(&self.path, self.last.insert(attempt))
    }

    /// Where the planner opens again, in an app started at `now_ms`.
    fn to_reopen(&self, now_ms: u64) -> Option<Surface> {
        let last = self.last.as_ref()?;
        let restarted = now_ms.saturating_sub(last.t_ms) < RESTARTED_WITHIN.as_millis() as u64;
        last.reopen.filter(|_| restarted)
    }

    /// Whether `version` may be installed now.
    fn may_try(&self, version: &str, now_ms: u64) -> bool {
        self.last.as_ref().is_none_or(|a| {
            a.version != version || now_ms.saturating_sub(a.t_ms) >= RETRY_AFTER.as_millis() as u64
        })
    }
}

struct Downloaded {
    version: String,
    /// None in a rehearsal.
    installer: Option<(Update, Vec<u8>)>,
}

/// What the player asks for in Settings, and where the answer goes.
enum Ask {
    /// Answered with the version that is ready to install, if there is one.
    Check(Sender<Result<Option<String>, String>>),
    /// Answered only if the app is still running after it.
    Install(Sender<Result<(), String>>),
}

/// Hands the player's asks to the updates' thread.
pub struct Updates(mpsc::Sender<Ask>);

impl Updates {
    async fn ask<T>(&self, ask: fn(Sender<Result<T, String>>) -> Ask) -> Result<T, String> {
        let (reply, mut answer) = channel(1);
        let _ = self.0.send(ask(reply));
        let answer = answer.recv().await;
        answer.unwrap_or_else(|| Err("Updates aren’t available right now.".into()))
    }
}

/// Checks for an update now, and downloads it. Returns the version that is ready to install.
#[tauri::command]
pub async fn update_check(updates: State<'_, Updates>) -> Result<Option<String>, String> {
    updates.ask(Ask::Check).await
}

/// Installs the downloaded update now, whether or not a game is on.
#[tauri::command]
pub async fn update_install(updates: State<'_, Updates>) -> Result<(), String> {
    updates.ask(Ask::Install).await
}

/// Starts the checks, on their own thread for the life of the app.
pub fn start(app: AppHandle, shared: Arc<Shared>, cache_dir: &Path) {
    let (asks, asked) = mpsc::channel();
    app.manage(Updates(asks));
    let updater = Updater {
        app,
        shared,
        attempts: Attempts::open(cache_dir.join(ATTEMPT_FILE)),
        ready: None,
        next_check: Instant::now() + FIRST_CHECK,
    };
    threads::spawn("buddy-updates", "the update checks", move || {
        updater.run(&asked)
    });
}

/// What the updates' thread keeps.
struct Updater {
    app: AppHandle,
    shared: Arc<Shared>,
    attempts: Attempts,
    ready: Option<Downloaded>,
    next_check: Instant,
}

impl Updater {
    fn run(mut self, asked: &Receiver<Ask>) {
        if !DEV && let Some(on) = self.attempts.to_reopen(now_ms()) {
            reopen_panel(&self.app, &self.shared, on);
        }
        loop {
            let ask = match asked.recv_timeout(TICK) {
                Ok(ask) => Some(ask),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if let Some(Ask::Check(reply)) = &ask {
                let _ = reply.blocking_send(self.check());
            } else if !DEV && Instant::now() >= self.next_check {
                let _ = self.check();
            }
            // The player's word goes over a game and over a failed try.
            if let Some(Ask::Install(reply)) = ask {
                if let Some(installed) = self.install() {
                    let _ = reply.blocking_send(installed);
                }
            } else if self.may_install() {
                self.install();
            }
        }
    }

    /// Looks for a newer version and downloads it. The version that is ready to install.
    fn check(&mut self) -> Result<Option<String>, String> {
        let have = self.ready.as_ref().map(|d| d.version.as_str());
        let found = look(&self.app, have);
        let wait = if found.is_ok() {
            CHECK_EVERY
        } else {
            CHECK_AGAIN
        };
        self.next_check = Instant::now() + wait;
        let found = found.map_err(|e| {
            log::warn!("update check: {e}");
            "Couldn’t check for updates."
        })?;
        if let Some(downloaded) = found {
            log::info!("update {} is downloaded", downloaded.version);
            self.shared.set_update(Some(downloaded.version.clone()));
            self.ready = Some(downloaded);
        }
        Ok(self.ready.as_ref().map(|d| d.version.clone()))
    }

    /// Whether an update is ready and may install by itself: it counts down to that first, unless the
    /// player may be in a game or one starts meanwhile.
    fn may_install(&self) -> bool {
        let Some(Downloaded { version, installer }) = &self.ready else {
            return false;
        };
        let rehearsal = installer.is_none();
        if !rehearsal && !self.attempts.may_try(version, now_ms()) {
            return false;
        }
        let in_game = || {
            let planner = self.app.try_state::<Arc<Planner>>();
            self.shared
                .may_be_in_game(planner.is_some_and(|p| p.match_on()))
        };
        !in_game() && update_toast::count_down(&self.app, &self.shared, version, in_game)
    }

    /// Installs the update that is ready, if one is. The app is still running after it only if that
    /// failed, or in a rehearsal.
    fn install(&mut self) -> Option<Result<(), String>> {
        let downloaded = self.ready.take()?;
        let installed = install_now(&self.app, &mut self.attempts, &downloaded);
        update_toast::hide(&self.app);
        self.shared.set_update(None);
        Some(installed.map_err(|e| {
            let version = &downloaded.version;
            log::error!("update {version} dropped until the next check: {e}");
            "Couldn’t install it.".into()
        }))
    }
}

/// Opens the planner again after an update.
fn reopen_panel(app: &AppHandle, shared: &Shared, on: Surface) {
    let give_up = Instant::now() + REOPEN_WITHIN;
    while !panel::is_ready(shared, on) {
        if Instant::now() >= give_up {
            log::warn!("the planner stays closed after the update");
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let opening = app.clone();
    let _ = app.run_on_main_thread(move || panel::open(&opening));
}

/// Installs the update. On Windows that ends the process, unless the installer couldn't be
/// started. A Mac's app is swapped for the new one where it stands, and has to start it itself.
fn install_now(
    app: &AppHandle,
    attempts: &mut Attempts,
    downloaded: &Downloaded,
) -> Result<(), Box<dyn std::error::Error>> {
    let version = &downloaded.version;
    let Some((update, installer)) = &downloaded.installer else {
        log::info!("update rehearsal: this is where {version} would install");
        std::thread::sleep(TICK);
        return Ok(());
    };
    let attempt = Attempt {
        version: version.clone(),
        t_ms: now_ms(),
        reopen: panel::hand_over(),
    };
    // Without the note a failing installer could loop, so no note, no install.
    attempts.note(attempt)?;
    log::info!("installing update {version}; TFT Buddy restarts itself");
    update.install(installer)?;
    if cfg!(target_os = "macos") {
        app.restart();
    }
    Ok(())
}

/// [`fetch`]. Dev builds never update: they'd replace themselves with a release. When asked to check,
/// they rehearse an update to their own version, which goes the same way and installs nothing.
fn look(
    app: &AppHandle,
    have: Option<&str>,
) -> Result<Option<Downloaded>, tauri_plugin_updater::Error> {
    if !DEV {
        return block_on(fetch(app, have, PATIENCE));
    }
    Ok(have.is_none().then(|| Downloaded {
        version: app.package_info().version.to_string(),
        installer: None,
    }))
}

/// The newest version, downloaded and its signature checked, if it's newer than this one and than
/// the one already downloaded (`have`).
async fn fetch<R: Runtime>(
    app: &AppHandle<R>,
    have: Option<&str>,
    patience: Duration,
) -> Result<Option<Downloaded>, tauri_plugin_updater::Error> {
    let exiting = app.clone();
    let update = app
        .updater_builder()
        // `timeout` would be for the check alone.
        .configure_client(move |client| client.read_timeout(patience))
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
    Ok(Some(Downloaded {
        version: update.version.clone(),
        installer: Some((update, installer)),
    }))
}

#[cfg(test)]
mod tests {
    use tauri::test::{mock_builder, mock_context, noop_assets};
    use tauri_plugin_updater::Error;

    use super::*;
    use crate::data::testing::{answer, serve};

    fn attempts(last: Option<Attempt>) -> Attempts {
        let path = "unsaved.json".into();
        Attempts { path, last }
    }

    #[test]
    fn a_download_that_stalls_is_given_up() {
        let (_tested, done) = mpsc::channel::<()>();
        let site = serve(move |request| {
            if request[0].contains("installer") {
                // Not a word, and the line closed in the end so a failure shows.
                let _ = done.recv_timeout(Duration::from_secs(10));
                return Vec::new();
            }
            let host = request.iter().find_map(|line| line.strip_prefix("host: "));
            let url = format!("http://{}/installer", host.unwrap());
            let newest = serde_json::json!({ "version": "99.0.0", "url": url, "signature": "" });
            answer("200 OK", "", newest.to_string().as_bytes())
        });
        let mut context = mock_context(noop_assets());
        let config = serde_json::json!({ "endpoints": [site], "pubkey": "" });
        let plugins = &mut context.config_mut().plugins.0;
        plugins.insert("updater".into(), config);
        let plugin = tauri_plugin_updater::Builder::new().build();
        let app = mock_builder().plugin(plugin).build(context).unwrap();

        let fetched = block_on(fetch(app.handle(), None, Duration::from_secs(1)));
        let given_up = matches!(&fetched, Err(Error::Reqwest(e)) if e.is_timeout());
        assert!(given_up, "{:?}", fetched.err());
    }

    #[test]
    fn a_failed_install_isnt_repeated_in_a_loop() {
        let retry = RETRY_AFTER.as_millis() as u64;
        let last = Attempt {
            version: "0.2.0".into(),
            t_ms: 1_000,
            reopen: None,
        };
        assert!(attempts(None).may_try("0.2.0", 1_000));
        let tried = attempts(Some(last));
        assert!(!tried.may_try("0.2.0", 1_000 + retry - 1));
        assert!(tried.may_try("0.2.0", 1_000 + retry));
        // The fix for a broken installer is the next version, which goes at once.
        assert!(tried.may_try("0.2.1", 1_001));
    }

    #[test]
    fn an_attempt_that_cant_be_written_down_counts_too() {
        // A file where its folder should be.
        let mut attempts = Attempts::open(Path::new("Cargo.toml").join(ATTEMPT_FILE));
        let attempt = Attempt {
            version: "0.2.0".into(),
            t_ms: 1_000,
            reopen: None,
        };
        assert!(attempts.note(attempt).is_err());
        assert!(!attempts.may_try("0.2.0", 1_001));
    }

    #[test]
    fn the_planner_opens_again_only_in_the_app_the_installer_started() {
        // As the versions before this one wrote it.
        let closed: Attempt = serde_json::from_str(r#"{"version":"0.2.0","t_ms":1000}"#).unwrap();
        assert_eq!(attempts(Some(closed.clone())).to_reopen(1_000), None);
        let open = Attempt {
            reopen: Some(Surface::Game),
            ..closed
        };
        let soon = RESTARTED_WITHIN.as_millis() as u64;
        let updated = attempts(Some(open));
        assert_eq!(updated.to_reopen(1_000 + soon - 1), Some(Surface::Game));
        assert_eq!(updated.to_reopen(1_000 + soon), None);
        assert_eq!(attempts(None).to_reopen(1_000), None);
    }
}
