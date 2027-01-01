//! macOS's half of the windows over the game. Tauri's windows become panels that never activate
//! the app: a click on the button, or the planner taking the keyboard, leaves TFT the active app,
//! and it has the keyboard back as soon as the planner closes.
//!
//! The rest of the app counts in pixels; macOS places windows in points, from the bottom left of
//! the main display. Everything that touches a window runs on the main thread.

use std::ptr::NonNull;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use block2::RcBlock;
use buddy_capture::GameWindow;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, NSObject, Sel};
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, define_class, ffi, msg_send, sel};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSEvent, NSEventMask, NSFloatingWindowLevel, NSPanel,
    NSResponder, NSRunningApplication, NSScreenSaverWindowLevel, NSWindow,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowLevel, NSWindowStyleMask,
};
use objc2_core_graphics::{
    CGDisplayBounds, CGEventSource, CGEventSourceStateID, CGMainDisplayID, CGMouseButton,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use tauri::{PhysicalPosition, WebviewWindow, WindowEvent};

use super::Rect;
use crate::locks::lock;
use crate::windows::panel::Surface;

/// How long after its last move a window still counts as dragged: macOS may say where it was
/// dropped after the mouse button is up.
const DRAG_TAIL: Duration = Duration::from_millis(300);

/// Pixels to a point where the windows go: the game's display, or the desk's.
static SCALE: AtomicU32 = AtomicU32::new(1);
/// The window with the keyboard, of those that can have it; 0 for none.
static KEYBOARD: AtomicIsize = AtomicIsize::new(0);
/// The window the player last dragged.
static DRAG: Mutex<Option<Drag>> = Mutex::new(None);
/// The windows cut down to parts of themselves ([`set_region`]), in their own pixels.
static REGIONS: Mutex<Vec<(isize, Vec<Rect>)>> = Mutex::new(Vec::new());

struct Drag {
    raw: isize,
    moved: Instant,
}

define_class!(
    // SAFETY: NSPanel may be subclassed, and this has no ivars or `Drop`.
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "BuddyPopup"]
    struct Popup;

    impl Popup {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            false
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }
    }
);

define_class!(
    // SAFETY: NSPanel may be subclassed, and this has no ivars or `Drop`.
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "BuddyKeyboardPanel"]
    struct KeyboardPanel;

    impl KeyboardPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }
    }
);

/// The window behind a handle. `None` off the main thread, where none may be touched.
fn window(raw: isize) -> Option<&'static NSWindow> {
    if MainThreadMarker::new().is_none() {
        log::error!("a window was touched off the main thread");
        return None;
    }
    // SAFETY: a handle of [`handle`]'s, to one of our own windows, which live as long as the app.
    unsafe { (raw as *const NSWindow).as_ref() }
}

/// Keeps the app from ever making itself the active one. The event loop asks for that as it
/// launches, and macOS grants it when the first window shows, which is over the game: TFT would
/// lose the front each time the app starts or restarts beside it. Tauri has no setting for it.
/// Called once the event loop is made, before it runs.
pub fn never_activate() {
    extern "C-unwind" fn stay(_: &AnyObject, _: Sel, _: Bool) {}

    let Some(class) = AnyClass::get(c"TaoApp") else {
        log::warn!("the app may take the front from TFT as it starts: it isn't tao's");
        return;
    };
    let stay: extern "C-unwind" fn(&'static AnyObject, Sel, Bool) = stay;
    // SAFETY: the method takes a flag and returns nothing, as its type says and `stay` does. It's
    // added to the event loop's own class, over NSApplication's.
    unsafe {
        ffi::class_replaceMethod(
            std::ptr::from_ref(class).cast_mut(),
            sel!(activateIgnoringOtherApps:),
            std::mem::transmute::<extern "C-unwind" fn(&'static AnyObject, Sel, Bool), Imp>(stay),
            c"v@:B".as_ptr(),
        );
    }
}

/// The window's native handle, as a plain integer so it can cross threads.
pub fn handle(window: &WebviewWindow) -> Option<isize> {
    window.ns_window().ok().map(|w| w as isize)
}

/// Turns the window into a panel of `class` that floats over the game, fullscreen or not, and never
/// activates the app.
fn into_panel(raw: isize, class: &'static AnyClass, level: NSWindowLevel) {
    let Some(window) = window(raw) else { return };
    let object: &AnyObject = window.as_ref();
    if class.instance_size() > object.class().instance_size() {
        log::error!("couldn't make a window a panel: it's too small for one");
    } else {
        // SAFETY: a subclass of NSWindow, as the window's own class is, that adds nothing to it
        // and fits where it was.
        unsafe { ffi::object_setClass(std::ptr::from_ref(object).cast_mut(), class) };
        window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
        // A window made a panel later has to tell the window server itself.
        let prevents = sel!(_setPreventsActivation:);
        // SAFETY: asked for first, and it takes a flag.
        unsafe {
            let responds: bool = msg_send![window, respondsToSelector: prevents];
            if responds {
                let _: () = msg_send![window, _setPreventsActivation: true];
            }
        }
    }
    window.setHidesOnDeactivate(false);
    // macOS fades a panel in and out otherwise, and a mark must go at once.
    window.setAnimationBehavior(NSWindowAnimationBehavior::None);
    live_on(window, Surface::Game);
    window.setLevel(level);
}

/// Which Spaces the window is on. Over the game it's on the game's alone, the one it's shown on, and
/// slides away with it. On the desk it's on every one, until the player closes it.
fn live_on(window: &NSWindow, over: Surface) {
    let spaces = match over {
        Surface::Desk => {
            NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary
        }
        Surface::Game => NSWindowCollectionBehavior::MoveToActiveSpace,
    };
    window.setCollectionBehavior(
        spaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
}

/// Above a fullscreen game. What takes clicks goes one above what lets them through, and the
/// planner above both.
fn over_the_game() -> NSWindowLevel {
    NSScreenSaverWindowLevel
}

/// Makes the window a bare panel that never has the keyboard. It takes clicks, or with
/// `click_through` lets every click through to the game.
pub fn popup(raw: isize, click_through: bool) {
    let level = over_the_game() + NSWindowLevel::from(!click_through);
    into_panel(raw, Popup::class(), level);
    pass_clicks(raw, click_through);
}

/// Makes the planner a panel that takes the keyboard without activating the app.
pub fn keyboard_panel(planner: &WebviewWindow) {
    let Some(raw) = handle(planner) else { return };
    into_panel(raw, KeyboardPanel::class(), over_the_game() + 2);
    refuse_siri(planner);
    planner.on_window_event(move |event| {
        if let WindowEvent::Focused(focused) = event {
            keyboard_moved(raw, *focused);
        }
    });
}

/// Keeps Siri's window off the text boxes. macOS 27 attaches a small one to the box with the keyboard,
/// empty or not, and it takes what's typed while the pointer is over the box. AppKit first asks the web
/// view whether it may, and WebKit says yes, whatever the view's `writingToolsBehavior`. So Wry's class
/// of web view, which all our windows use, says no.
fn refuse_siri(planner: &WebviewWindow) {
    extern "C-unwind" fn no(_: &AnyObject, _: Sel) -> Bool {
        Bool::NO
    }

    let asked = planner.with_webview(|webview| {
        let selector = sel!(allowsWritingToolsAffordance);
        let Some(webkit) = AnyClass::get(c"WKWebView") else {
            return;
        };
        // Before macOS 15.4 there's nothing to refuse.
        let Some(original) = webkit.instance_method(selector) else {
            return;
        };
        // SAFETY: the window's web view, alive for this call, on the main thread.
        let view = unsafe { &*webview.inner().cast::<AnyObject>() };
        // The system may have put a class of its own over Wry's.
        let wry = std::iter::successors(Some(view.class()), |class| class.superclass())
            .find(|class| class.superclass() == Some(webkit));
        let added = wry.is_some_and(|wry| {
            let no: extern "C-unwind" fn(&'static AnyObject, Sel) -> Bool = no;
            // SAFETY: the same signature as the method it overrides, whose encoding it takes.
            unsafe {
                    ffi::class_addMethod(
                        std::ptr::from_ref(wry).cast_mut(),
                        selector,
                        std::mem::transmute::<
                            extern "C-unwind" fn(&'static AnyObject, Sel) -> Bool,
                            Imp,
                        >(no),
                        ffi::method_getTypeEncoding(original),
                    )
                }
                .as_bool()
        });
        if !added {
            log::warn!("Siri may take the keyboard from the search: the web view isn't Wry's");
        }
    });
    if let Err(e) = asked {
        log::warn!("Siri may take the keyboard from the search: {e}");
    }
}

/// Has `act` do something to the planner's window on the main thread.
fn on_main(planner: &WebviewWindow, act: impl FnOnce(&NSWindow) + Send + 'static) {
    let of = planner.clone();
    let _ = planner.run_on_main_thread(move || {
        if let Some(planner) = handle(&of).and_then(window) {
            act(planner);
        }
    });
}

/// Shows the planner with the keyboard: over the game, or on the desk among the other apps'
/// windows, where it mustn't cover what macOS itself asks.
pub fn show_with_keyboard(planner: &WebviewWindow, over: Surface) {
    on_main(planner, move |window| {
        live_on(window, over);
        window.setLevel(match over {
            Surface::Desk => NSFloatingWindowLevel,
            Surface::Game => over_the_game() + 2,
        });
        window.orderFrontRegardless();
        window.makeKeyWindow();
    });
}

/// Tauri says whether a window took the keyboard or lost it.
fn keyboard_moved(raw: isize, focused: bool) {
    if focused {
        KEYBOARD.store(raw, Ordering::SeqCst);
    } else {
        let _ = KEYBOARD.compare_exchange(raw, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

pub fn has_keyboard(raw: isize) -> bool {
    raw != 0 && KEYBOARD.load(Ordering::SeqCst) == raw
}

/// The game's app is in front. It stays so while the planner has the keyboard.
pub fn in_front(game: &GameWindow) -> bool {
    buddy_capture::front_pid() == Some(game.pid)
}

/// Gives the game's app the front back, if it lost it.
pub fn focus(game: &GameWindow) {
    if in_front(game) {
        return;
    }
    let app = i32::try_from(game.pid)
        .ok()
        .and_then(NSRunningApplication::runningApplicationWithProcessIdentifier);
    if let Some(app) = app {
        app.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

/// No popup here can take the keyboard from the planner.
pub fn give_keyboard(_: isize) {}

/// An app here takes the front when it opens a window for the player.
pub fn hand_over_keyboard() {}

pub fn pass_clicks(raw: isize, through: bool) {
    if let Some(window) = window(raw) {
        window.setIgnoresMouseEvents(through);
    }
}

/// How many pixels a point is where the windows go now.
pub fn set_scale(scale: f64) {
    SCALE.store((scale.round() as u32).max(1), Ordering::SeqCst);
}

fn scale() -> f64 {
    f64::from(SCALE.load(Ordering::SeqCst))
}

/// The main display's height in points, which macOS measures up from the bottom of.
fn main_height() -> f64 {
    CGDisplayBounds(CGMainDisplayID()).size.height
}

/// A spot in pixels from the top left, as a frame in points from the bottom left.
fn frame(rect: Rect) -> NSRect {
    let s = scale();
    let (x, y, w, h) = (
        f64::from(rect.x) / s,
        f64::from(rect.y) / s,
        f64::from(rect.width) / s,
        f64::from(rect.height) / s,
    );
    NSRect::new(NSPoint::new(x, main_height() - y - h), NSSize::new(w, h))
}

/// Where the mouse pointer is on screen, in pixels.
pub fn pointer() -> Option<(i32, i32)> {
    let at = NSEvent::mouseLocation();
    let px = |points: f64| (points * scale()).floor() as i32;
    Some((px(at.x), px(main_height() - at.y)))
}

fn button_held() -> bool {
    CGEventSource::button_state(
        CGEventSourceStateID::CombinedSessionState,
        CGMouseButton::Left,
    )
}

/// macOS drags the window itself and asks nothing on the way, so it can leave the game; it's put
/// back inside once it's let go, where its remembered spot is.
pub fn keep_drags_inside(_: isize) {}

pub fn set_drag_area(_: Option<Rect>) {}

/// The player is dragging this window. Nothing may place it meanwhile: it would jump between there and
/// the pointer.
pub fn dragging(raw: isize) -> bool {
    lock(&DRAG)
        .as_ref()
        .is_some_and(|drag| drag.raw == raw && (button_held() || drag.moved.elapsed() < DRAG_TAIL))
}

/// Where a window Tauri says moved is, in the pixels the app counts in.
pub fn moved_to(window: &WebviewWindow, at: PhysicalPosition<i32>) -> (i32, i32) {
    let ratio = scale() / window.scale_factor().unwrap_or(1.0);
    let px = |v: i32| (f64::from(v) * ratio).round() as i32;
    (px(at.x), px(at.y))
}

/// Whether the window went from where it was put to `to` because the player dragged it. Points
/// round, so a pixel off is where it was put.
pub fn dragged(raw: isize, from: (i32, i32), to: (i32, i32)) -> bool {
    if (from.0 - to.0).abs() <= 1 && (from.1 - to.1).abs() <= 1 {
        return false;
    }
    if !button_held() {
        return dragging(raw);
    }
    let moved = Instant::now();
    *lock(&DRAG) = Some(Drag { raw, moved });
    true
}

/// Moves and sizes the planner, shown or not.
pub fn move_to(planner: &WebviewWindow, to: Rect) {
    on_main(planner, move |window| {
        window.setFrame_display(frame(to), true);
    });
}

/// Shows the window here, over the game, without the keyboard. The one it's to go beneath is the
/// planner, whose level keeps it above every popup over the game. On the desk its level is below
/// theirs, and they cover it.
pub fn place(raw: isize, rect: Rect, above: Option<isize>) {
    if let Some(window) = window(raw) {
        window.setFrame_display(frame(rect), true);
    }
    raise(raw, above);
    if let Some(window) = window(raw) {
        buddy_capture::put_over_game(number(window), Some(window.frame().origin.x));
    }
}

/// The window server's id for it.
fn number(window: &NSWindow) -> u32 {
    window.windowNumber() as u32
}

/// As [`place`], where the window is, in case another window came up. One whose Space the player has
/// just left stays there: this would bring it along.
pub fn raise(raw: isize, _: Option<isize>) {
    if let Some(window) = window(raw)
        && (!window.isVisible() || window.isOnActiveSpace())
    {
        window.orderFrontRegardless();
        follow_pointer();
    }
}

pub fn hide(raw: isize) {
    if let Some(window) = window(raw) {
        buddy_capture::put_over_game(number(window), None);
        window.orderOut(None);
    }
}

/// Has the window take clicks only on these rectangles, in its own pixels; elsewhere they go to
/// the game. macOS lets a window take all clicks or none, so it's switched as the pointer comes
/// and goes: on each move of it, before a click can follow.
pub fn set_region(raw: isize, rects: &[Rect]) {
    {
        let mut regions = lock(&REGIONS);
        regions.retain(|(r, _)| *r != raw);
        regions.push((raw, rects.to_vec()));
    }
    watch_pointer();
    follow_pointer();
}

/// Calls [`follow_pointer`] each time the pointer moves, over our windows or any other's. Only
/// that it moved: no click or key is watched.
fn watch_pointer() {
    static WATCHING: AtomicBool = AtomicBool::new(false);
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let elsewhere = RcBlock::new(|_: NonNull<NSEvent>| follow_pointer());
    let here = RcBlock::new(|event: NonNull<NSEvent>| {
        follow_pointer();
        event.as_ptr()
    });
    let moves = NSEventMask::MouseMoved | NSEventMask::LeftMouseDragged;
    let elsewhere = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(moves, &elsewhere);
    // SAFETY: the block hands on the event it was given.
    let here = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(moves, &here) };
    if elsewhere.is_none() || here.is_none() {
        log::warn!("couldn't follow the pointer: the tick boxes may not take clicks");
    }
    // For the life of the app.
    std::mem::forget((elsewhere, here));
}

fn follow_pointer() {
    let at = NSEvent::mouseLocation();
    let s = scale();
    for (raw, rects) in lock(&REGIONS).iter() {
        let Some(window) = window(*raw) else { return };
        let frame = window.frame();
        let (x, y) = (
            (at.x - frame.origin.x) * s,
            (frame.origin.y + frame.size.height - at.y) * s,
        );
        let on = rects.iter().any(|r| {
            let (dx, dy) = (x - f64::from(r.x), y - f64::from(r.y));
            (0.0..f64::from(r.width)).contains(&dx) && (0.0..f64::from(r.height)).contains(&dy)
        });
        if window.ignoresMouseEvents() == on {
            window.setIgnoresMouseEvents(!on);
        }
    }
}
