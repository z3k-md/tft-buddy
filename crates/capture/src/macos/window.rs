//! Finding the game in the window server's list, which names each window's app and process without
//! opening any (docs/compliance.md).

use std::ffi::c_void;
use std::ptr;
use std::sync::{Mutex, MutexGuard, PoisonError};

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect,
};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayIsBuiltin,
    CGDisplayMode, CGError, CGGetActiveDisplayList, CGMainDisplayID,
    CGRectMakeWithDictionaryRepresentation, CGWindowID, CGWindowListCopyWindowInfo,
    CGWindowListCreateDescriptionFromArray, CGWindowListOption, kCGWindowBounds,
    kCGWindowIsOnscreen, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
};
use objc2_foundation::NSProcessInfo;

use crate::GameWindow;
use crate::points::{Display, Points, client, display_of, on_display, title_bar_height, x_at_rest};

/// What the game's app may be called. `TFTClient-Mac-Shipping` is what it calls itself; the others
/// are for a client that changes that. The `apps` example lists what's on screen.
const GAME_NAMES: [&str; 4] = [
    "TFT",
    "Teamfight Tactics",
    "TFTClient",
    "TFTClient-Mac-Shipping",
];

/// A window as the window server lists it.
pub struct Listed {
    id: CGWindowID,
    pid: i32,
    owner: String,
    pub bounds: Points,
    /// On the desktop or Space being shown, and not minimized.
    on_screen: bool,
}

pub type Info = CFDictionary<CFString, CFType>;

fn listed(info: &Info) -> Option<Listed> {
    fn get<T: objc2_core_foundation::ConcreteType>(
        info: &Info,
        key: &CFString,
    ) -> Option<CFRetained<T>> {
        info.get(key)?.downcast::<T>().ok()
    }
    // SAFETY: the keys are constants of the system's.
    let (number, owner_pid, owner_name, bounds, on_screen) = unsafe {
        (
            kCGWindowNumber,
            kCGWindowOwnerPID,
            kCGWindowOwnerName,
            kCGWindowBounds,
            kCGWindowIsOnscreen,
        )
    };
    let mut rect = CGRect::default();
    let bounds = get::<CFDictionary>(info, bounds)?;
    // SAFETY: a dictionary the window server made of a rectangle, and an out pointer to a local.
    if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds), &mut rect) } {
        return None;
    }
    Some(Listed {
        id: get::<CFNumber>(info, number)?.as_i64()? as CGWindowID,
        pid: get::<CFNumber>(info, owner_pid)?.as_i32()?,
        owner: get::<CFString>(info, owner_name).map_or_else(String::new, |s| s.to_string()),
        bounds: points(rect),
        on_screen: get::<CFBoolean>(info, on_screen).is_some_and(|b| b.as_bool()),
    })
}

fn points(rect: CGRect) -> Points {
    Points {
        x: rect.origin.x,
        y: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    }
}

fn read_list(list: Option<CFRetained<CFArray>>) -> Vec<Listed> {
    let Some(list) = list else {
        return Vec::new();
    };
    // SAFETY: the window server's lists hold one such dictionary for each window.
    let list: CFRetained<CFArray<Info>> = unsafe { CFRetained::cast_unchecked(list) };
    list.iter().filter_map(|info| listed(&info)).collect()
}

fn all_windows() -> Vec<Listed> {
    // A program with no app of its own must have talked to the window server first.
    CGMainDisplayID();
    let which = CGWindowListOption::OptionAll | CGWindowListOption::ExcludeDesktopElements;
    read_list(CGWindowListCopyWindowInfo(which, 0))
}

pub fn window(id: CGWindowID) -> Option<Listed> {
    windows_of(&[id]).into_iter().find(|w| w.id == id)
}

/// These windows, all as they were at one moment.
fn windows_of(ids: &[CGWindowID]) -> Vec<Listed> {
    let mut ids: Vec<_> = ids.iter().map(|&id| id as usize as *const c_void).collect();
    // SAFETY: the list is of the ids themselves, as the call below takes them, so nothing is
    // retained (no callbacks), and `ids` is copied.
    let ids = unsafe { CFArray::new(None, ids.as_mut_ptr(), ids.len() as isize, ptr::null()) };
    let Some(ids) = ids else { return Vec::new() };
    // SAFETY: an array of window ids.
    read_list(unsafe { CGWindowListCreateDescriptionFromArray(Some(&ids)) })
}

/// The app's windows over the game, and how far right each was put, in points.
static OVER_GAME: Mutex<Vec<(CGWindowID, f64)>> = Mutex::new(Vec::new());

fn over_game() -> MutexGuard<'static, Vec<(CGWindowID, f64)>> {
    OVER_GAME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One of the app's windows was put over the game, `x` points from the left, or hidden (`None`).
/// They tell a game that moves from one whose Space slides away ([`x_at_rest`]).
pub fn put_over_game(id: CGWindowID, x: Option<f64>) {
    let mut over = over_game();
    over.retain(|(other, _)| *other != id);
    over.extend(x.map(|x| (id, x)));
}

/// `game` as it will be once the Spaces are still, if it was at `known_x` before.
fn at_rest(game: Listed, known_x: f64) -> Option<Listed> {
    let over = over_game().clone();
    if over.is_empty() || (game.bounds.x - known_x).abs() < 1.0 {
        return Some(game);
    }
    // All at once: they slide on between two looks.
    let ids: Vec<_> = over.iter().map(|(id, _)| *id).chain([game.id]).collect();
    let now = windows_of(&ids);
    let x_of = |id| now.iter().find(|w| w.id == id).map(|w| w.bounds.x);
    let places = over.iter().filter_map(|&(id, put)| Some((put, x_of(id)?)));
    let x = x_at_rest(x_of(game.id)?, known_x, places);
    let bounds = Points { x, ..game.bounds };
    Some(Listed { bounds, ..game })
}

/// Whether an app of this name is the game. Dev builds take another app for it when
/// `TFT_BUDDY_GAME` names one, to try the capture and the overlay without a match.
fn is_game(owner: &str) -> bool {
    if cfg!(debug_assertions)
        && let Ok(name) = std::env::var("TFT_BUDDY_GAME")
    {
        return owner == name;
    }
    GAME_NAMES.contains(&owner)
}

pub fn display_under(window: &Listed) -> Option<Display> {
    display_of(&window.bounds, &displays())
}

fn displays() -> Vec<Display> {
    let mut ids = [CGDirectDisplayID::default(); 16];
    let mut count = 0;
    // SAFETY: room for as many ids as it's told, and an out pointer to a local.
    let got = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
    if got != CGError::Success {
        return Vec::new();
    }
    let system = NSProcessInfo::processInfo().operatingSystemVersion();
    let title_bar = title_bar_height(system.majorVersion);
    let display = |&id: &CGDirectDisplayID| {
        let mode = CGDisplayCopyDisplayMode(id);
        let (points_wide, pixels_wide) = (
            CGDisplayMode::width(mode.as_deref()),
            CGDisplayMode::pixel_width(mode.as_deref()),
        );
        Display {
            bounds: points(CGDisplayBounds(id)),
            builtin: CGDisplayIsBuiltin(id),
            scale: (pixels_wide / points_wide.max(1)).max(1) as u32,
            title_bar,
        }
    };
    ids[..count as usize].iter().map(display).collect()
}

/// The process of the app in front.
pub fn front_pid() -> Option<u32> {
    autoreleasepool(|_| {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        u32::try_from(app.processIdentifier()).ok()
    })
}

fn describe(window: &Listed) -> Option<GameWindow> {
    let display = display_under(window)?;
    let pid = u32::try_from(window.pid).ok()?;
    Some(GameWindow {
        id: window.id as isize,
        pid,
        client: client(&window.bounds, &display),
        scale: display.scale,
        minimized: !window.on_screen || !on_display(&window.bounds, &display),
        foreground: front_pid() == Some(pid),
    })
}

/// Finds the game's window: the largest its app has, one on screen before any that isn't.
pub fn find_game_window() -> Option<GameWindow> {
    autoreleasepool(|_| {
        let windows = all_windows().into_iter().filter(|w| is_game(&w.owner));
        let largest = windows.max_by(|a, b| {
            let by_area = a.bounds.area().total_cmp(&b.bounds.area());
            a.on_screen.cmp(&b.on_screen).then(by_area)
        })?;
        describe(&largest)
    })
}

/// Re-reads a window found earlier by [`find_game_window`]: whether it still exists, is in front
/// or off screen, and where its client area is.
pub fn refresh_game_window(known: &GameWindow) -> Option<GameWindow> {
    autoreleasepool(|_| {
        let window = window(known.id as CGWindowID)?;
        // An id used again could belong to another process by now.
        if u32::try_from(window.pid) != Ok(known.pid) {
            return None;
        }
        let known_x = f64::from(known.client.x) / f64::from(known.scale.max(1));
        describe(&at_rest(window, known_x)?)
    })
}

/// [`find_game_window`], given the window it found last: while that one is still on screen, there's
/// no going through every window for it.
pub fn find_game_window_again(last: &GameWindow) -> Option<GameWindow> {
    refresh_game_window(last)
        .filter(|w| !w.minimized)
        .or_else(find_game_window)
}

/// Every app with a window on screen, by the name [`GAME_NAMES`] would need, and its largest
/// window's size in points: for finding what the game calls itself.
pub fn apps_on_screen() -> Vec<(String, f64, f64)> {
    let mut windows = all_windows();
    windows.retain(|w| w.on_screen && !w.owner.is_empty());
    windows.sort_by(|a, b| b.bounds.area().total_cmp(&a.bounds.area()));
    let mut apps: Vec<(String, f64, f64)> = Vec::new();
    for w in windows {
        if !apps.iter().any(|(name, ..)| *name == w.owner) {
            apps.push((w.owner, w.bounds.width, w.bounds.height));
        }
    }
    apps
}
