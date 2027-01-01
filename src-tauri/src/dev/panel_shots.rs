//! Dev builds screenshot the planner panel while it's open, about once a second as long as it
//! changes, so a change to the UI can be discussed against what was just on it. The page says when it
//! may look different (src/panel/shots.ts): one that stands still costs nothing. A capture holds up
//! the panel's mouse input (about 90 ms on Windows, 30 on a Mac), so each one waits until the
//! player's hands are still ([`QUIET`]): never mid-drag.
//!
//! The panel's own page is captured (WebView2's CapturePreview, or WKWebView's snapshot on a Mac):
//! never the game or another window. A frame the same as the last one is skipped, and only the newest
//! [`KEEP`] stay, as `<unix ms>.png` in [`FOLDER`].

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use buddy_system::now_ms;
use tauri::AppHandle;

#[cfg(target_os = "macos")]
use self::macos::{input_idle, shoot};
#[cfg(windows)]
use self::windows::{input_idle, shoot};
use crate::threads;

pub const FOLDER: &str = "panel-shots";
/// How many screenshots are kept; older ones are deleted.
const KEEP: usize = 300;
const EVERY: Duration = Duration::from_secs(1);
/// How long the mouse and keyboard must have been still before a screenshot.
const QUIET: Duration = Duration::from_millis(400);
/// How often a screenshot that is due checks for that.
const QUIET_POLL: Duration = Duration::from_millis(50);

/// The panel may look different since the last screenshot.
static CHANGED: AtomicBool = AtomicBool::new(true);

/// From the panel's page, in dev builds.
#[tauri::command]
pub fn panel_changed() {
    CHANGED.store(true, Ordering::Relaxed);
}

/// Screenshots the panel, [`EVERY`] at most, while it's open and changes, for the life of the app.
pub fn start(app: AppHandle, dir: PathBuf) {
    let shown = dir.display().to_string();
    let started = threads::spawn("buddy-panel-shots", "the panel screenshots", move || {
        let mut last = None;
        let mut failed = false;
        loop {
            std::thread::sleep(EVERY);
            while crate::windows::panel::is_open() && input_idle() < QUIET {
                std::thread::sleep(QUIET_POLL);
            }
            if !crate::windows::panel::is_open() {
                CHANGED.store(true, Ordering::Relaxed);
                continue;
            }
            // Said once: it would repeat every second.
            if let Err(e) = shoot_changed(&CHANGED, &mut last, &dir, || shoot(&app))
                && !std::mem::replace(&mut failed, true)
            {
                log::warn!("couldn't screenshot the panel: {e}");
            }
        }
    });
    if started {
        log::info!("dev: screenshotting the open panel into {shown}");
    }
}

/// Saves a screenshot if the panel has `changed` and looks different from the `last`. One that fails
/// is still due.
fn shoot_changed(
    changed: &AtomicBool,
    last: &mut Option<Vec<u8>>,
    dir: &Path,
    shoot: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    // Before the screenshot: what changes during it is for the next.
    if !changed.swap(false, Ordering::Relaxed) {
        return Ok(());
    }
    let _span = buddy_perf::span("panel_shot");
    let saved = shoot().and_then(|png| {
        if last.as_ref() != Some(&png) {
            save(dir, &png).map_err(|e| e.to_string())?;
            *last = Some(png);
        }
        Ok(())
    });
    saved.inspect_err(|_| changed.store(true, Ordering::Relaxed))
}

/// Writes one screenshot and deletes the oldest past [`KEEP`].
fn save(dir: &Path, png: &[u8]) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join(format!("{}.png", now_ms())), png)?;
    let mut shots: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    // Same-length millisecond names: by name is by time.
    shots.sort();
    let excess = shots.len().saturating_sub(KEEP);
    for old in &shots[..excess] {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn input_idle() -> Duration {
    Duration::MAX
}

#[cfg(not(any(windows, target_os = "macos")))]
fn shoot(_: &AppHandle) -> Result<Vec<u8>, String> {
    Err("panel screenshots need Windows or a Mac".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::testing::TempDir;

    #[test]
    fn a_screenshot_that_fails_is_still_due() {
        let dir = TempDir::new("panel-shots-due");
        let (changed, mut last) = (AtomicBool::new(true), None);
        let mut shoot = |shot: Result<&[u8], &str>| {
            let shot = shot.map(<[u8]>::to_vec).map_err(str::to_owned);
            shoot_changed(&changed, &mut last, &dir, || shot)
        };
        assert!(shoot(Err("it didn't finish")).is_err());
        shoot(Ok(b"page")).unwrap();
        // Nothing changed since.
        shoot(Err("not asked for")).unwrap();
        assert_eq!(fs::read_dir(&*dir).unwrap().count(), 1);
    }

    #[test]
    fn saving_keeps_only_the_newest() {
        let dir = TempDir::new("panel-shots");
        for ms in 0..(KEEP as u64 + 5) {
            fs::write(
                dir.join(format!("{:013}.png", 1_000_000_000_000 + ms)),
                b"x",
            )
            .unwrap();
        }
        save(&dir, b"new").unwrap();
        let mut names: Vec<String> = fs::read_dir(&*dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), KEEP);
        // The 6 oldest went; the new one stayed.
        assert_eq!(names[0], format!("{:013}.png", 1_000_000_000_006u64));
        assert!(fs::read(dir.join(names.last().unwrap())).unwrap() == b"new");
    }
}
