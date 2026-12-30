//! Performance logging: how long everything the app does takes, on the clock and on the CPU.
//!
//! A [`span`] times the code it lives through, on its thread. Spans opened inside it are its
//! children, and its own cost is what they leave. [`took`] notes a wait measured some other way and
//! [`count`] something that only needs counting. All three do nothing but read one flag until
//! [`start`] opens a log.
//!
//! The log is JSON lines, each with its kind in `k` and, after the first, `t`: seconds since it
//! began. The calls of a stretch of time are summed up at each [`flush`]:
//!
//! - `session`: the first line; what ran, and on what.
//! - `window`: a stretch: its length `s`, and what was on screen through it ([`context`]).
//! - `sum`: every call of one span in that window: how many, the clock and CPU time they took
//!   (`self_*`: less their children's), and the spread of the clock times as a histogram, `h`,
//!   that adds up across windows and logs (spread.rs). `in` is the span they ran inside, `tag`
//!   which of several (a region, a capture).
//! - `slow`: that span's slowest call of the window, when it stood out.
//! - `count`: how often something counted happened in the window.
//! - Whatever else the app [`write`]s: `cpu` samples, one at the end of each window; the starts of
//!   matches.
//!
//! CPU time is a thread's own: what a span has another thread do (Windows' OCR, on the system's
//! pool) shows in its clock time and in the `cpu` samples of the threads ([`threads`]).

mod cpu;
mod gpu;
mod log;
mod spread;
mod stats;

use std::borrow::Cow;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub use cpu::{ThreadCpu, cycles_per_ms, machine_times, process_cycles, threads};
pub use gpu::{Busy, Gpus};
pub use log::{Context, context, flush, start, stop, write};
use stats::{Call, Key, Stats};

static ON: AtomicBool = AtomicBool::new(false);
static STATS: Mutex<Option<Stats>> = Mutex::new(None);

/// Whether a log is open: worth asking only before work done just for it.
#[inline]
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a span is one of: a region's name, say. Empty for none.
pub type Tag = Cow<'static, str>;

/// A span open on this thread.
struct Frame {
    name: &'static str,
    tag: Tag,
    /// What its finished children took.
    wall: Duration,
    cycles: u64,
}

thread_local! {
    static OPEN: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
}

/// Times from [`span`] until it's dropped.
#[must_use = "a span times until it's dropped: bind it to a name"]
pub struct Span {
    open: Option<Open>,
    /// It belongs to its thread.
    _thread: PhantomData<*const ()>,
}

struct Open {
    depth: usize,
    started: Instant,
    cycles: u64,
    size: Option<(u32, u32)>,
}

/// Times the code from here to the end of the span's life.
#[inline]
pub fn span(name: &'static str) -> Span {
    span_of(name, "")
}

/// A [`span`] that is one of several of its name.
#[inline]
pub fn span_of(name: &'static str, tag: &'static str) -> Span {
    Span {
        open: on().then(|| Open::new(name, tag)),
        _thread: PhantomData,
    }
}

impl Open {
    fn new(name: &'static str, tag: &'static str) -> Self {
        let depth = OPEN.with_borrow_mut(|open| {
            open.push(Frame {
                name,
                tag: tag.into(),
                wall: Duration::ZERO,
                cycles: 0,
            });
            open.len() - 1
        });
        Self {
            depth,
            started: Instant::now(),
            cycles: cpu::thread_cycles(),
            size: None,
        }
    }
}

impl Span {
    /// The size of the image it works on, for its slowest calls.
    pub fn size(mut self, size: (u32, u32)) -> Self {
        if let Some(open) = &mut self.open {
            open.size = Some(size);
        }
        self
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        let Some(open) = self.open.take() else {
            return;
        };
        let cycles = cpu::thread_cycles().saturating_sub(open.cycles);
        let wall = open.started.elapsed();
        let closed = OPEN.with_borrow_mut(|stack| {
            // A panic may have left spans above this one.
            stack.truncate(open.depth + 1);
            let frame = stack.pop()?;
            let parent = stack.last_mut().map(|p| {
                p.wall += wall;
                p.cycles += cycles;
                (p.name, p.tag.clone())
            });
            Some((frame, parent))
        });
        let Some((frame, parent)) = closed else {
            return;
        };
        add(
            Key {
                name: frame.name,
                tag: frame.tag,
                parent,
            },
            Call {
                started: open.started,
                wall,
                self_wall: wall.saturating_sub(frame.wall),
                cycles: Some((cycles, cycles.saturating_sub(frame.cycles))),
                size: open.size,
            },
        );
    }
}

/// Notes something that ended now and took `wall`, timed some other way: a wait in a queue, or
/// work in a window's page. It's no part of the span it's noted in.
pub fn took(name: &'static str, tag: impl Into<Tag>, wall: Duration) {
    let now = Instant::now();
    took_from(name, tag, now.checked_sub(wall).unwrap_or(now), wall);
}

/// [`took`], for something that began at `started` and may have ended a while ago.
pub fn took_from(name: &'static str, tag: impl Into<Tag>, started: Instant, wall: Duration) {
    if !on() {
        return;
    }
    add(
        Key {
            name,
            tag: tag.into(),
            parent: None,
        },
        Call {
            started,
            wall,
            self_wall: wall,
            cycles: None,
            size: None,
        },
    );
}

/// [`took`], for something that began at `t_ms`, Unix ms, as frames are dated: up to a millisecond
/// too long, as that's rounded down.
pub fn took_since(name: &'static str, tag: impl Into<Tag>, t_ms: u64) {
    if !on() {
        return;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let wall = now
        .unwrap_or_default()
        .saturating_sub(Duration::from_millis(t_ms));
    took(name, tag, wall);
}

/// Counts something that happened.
pub fn count(name: &'static str, tag: &'static str) {
    if on()
        && let Some(stats) = lock(&STATS).as_mut()
    {
        stats.count(name, tag);
    }
}

fn add(key: Key, call: Call) {
    if let Some(stats) = lock(&STATS).as_mut() {
        stats.add(key, call);
    }
}
