//! The log file: opened by [`start`], written a window at a time.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::Instant;

use serde::Serialize;
use serde_json::{Value, json};

use crate::cpu::cycles_per_ms;
use crate::stats::{Stats, round};
use crate::{ON, STATS, lock, on, span};

static LOG: Mutex<Option<Log>> = Mutex::new(None);

struct Log {
    file: File,
    began: Instant,
    /// When the window under way began, seconds.
    window: f64,
    context: Context,
}

/// What was on screen: windows differ by it, so a cost can be put down to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Context {
    /// As the game shows it ("3-2").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub round: Option<String>,
    /// The game-state reader's name for what the frames show.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    /// The planner panel is open.
    pub panel: bool,
}

#[derive(Serialize)]
struct Window<'a> {
    k: &'static str,
    t: f64,
    s: f64,
    #[serde(flatten)]
    context: &'a Context,
}

impl Log {
    fn now(&self) -> f64 {
        round(self.began.elapsed().as_secs_f64())
    }

    /// Writes what was gathered since the last window.
    fn flush(&mut self, stats: Stats) -> io::Result<()> {
        let t = self.now();
        let out = stats.summary(t, self.began, cycles_per_ms());
        let mut text = Vec::new();
        line(
            &mut text,
            &Window {
                k: "window",
                t,
                s: round(t - self.window),
                context: &self.context,
            },
        )?;
        out.sums.iter().try_for_each(|l| line(&mut text, l))?;
        out.slow.iter().try_for_each(|l| line(&mut text, l))?;
        out.counts.iter().try_for_each(|l| line(&mut text, l))?;
        self.window = t;
        self.file.write_all(&text)
    }
}

fn line(out: &mut Vec<u8>, value: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *out, value)?;
    out.push(b'\n');
    Ok(())
}

/// Opens a log named `name` in `dir`, keeping it and the newest others there, `keep` in all.
/// `about` goes on its first line. A log already open is closed first.
pub fn start(dir: &Path, name: &str, keep: usize, about: &Value) -> io::Result<PathBuf> {
    stop();
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("{name}.jsonl"));
    let mut file = File::create(&path)?;
    prune(dir, keep);
    let mut first = json!({
        "k": "session",
        "cycles_per_ms": cycles_per_ms().map(f64::round),
        "span_ns": span_ns(),
    });
    if let (Some(first), Some(about)) = (first.as_object_mut(), about.as_object()) {
        first.extend(about.clone());
    }
    let mut text = Vec::new();
    line(&mut text, &first)?;
    file.write_all(&text)?;
    *lock(&LOG) = Some(Log {
        file,
        began: Instant::now(),
        window: 0.0,
        context: Context::default(),
    });
    *lock(&STATS) = Some(Stats::default());
    ON.store(true, Ordering::Relaxed);
    Ok(path)
}

/// What timing one span costs: part of every span around it.
fn span_ns() -> u64 {
    const TRIES: u32 = 20;
    const SPANS: u32 = 50;
    *lock(&STATS) = Some(Stats::default());
    ON.store(true, Ordering::Relaxed);
    let tries = (0..TRIES).map(|_| {
        let started = Instant::now();
        for _ in 0..SPANS {
            drop(span("perf.probe"));
        }
        started.elapsed() / SPANS
    });
    // The quickest: another thread may take the core during any of them.
    let each = tries.min().unwrap_or_default();
    ON.store(false, Ordering::Relaxed);
    each.as_nanos() as u64
}

/// Deletes the oldest logs past `keep`: their names are their times.
fn prune(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut logs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    logs.sort();
    let excess = logs.len().saturating_sub(keep);
    for old in &logs[..excess] {
        let _ = fs::remove_file(old);
    }
}

/// Writes out the window under way and starts the next.
pub fn flush() -> io::Result<()> {
    if !on() {
        return Ok(());
    }
    let _span = span("perf.flush");
    let mut log = lock(&LOG);
    let Some(log) = log.as_mut() else {
        return Ok(());
    };
    let stats = lock(&STATS).replace(Stats::default());
    log.flush(stats.unwrap_or_default())
}

/// What's on screen now. A change ends the window under way, unless it's shorter than `least`
/// seconds: then the window goes on under the new one. Whether one ended.
pub fn context(now: Context, least: f64) -> io::Result<bool> {
    if !on() {
        return Ok(false);
    }
    let long = match lock(&LOG).as_ref() {
        Some(log) if log.context != now => log.now() - log.window >= least,
        _ => return Ok(false),
    };
    let ended = if long { flush() } else { Ok(()) };
    if let Some(log) = lock(&LOG).as_mut() {
        log.context = now;
    }
    ended.map(|()| long)
}

/// Adds a line of its own: `k`, `t`, and the fields of `value`.
pub fn write(kind: &str, value: &Value) -> io::Result<()> {
    let mut log = lock(&LOG);
    let Some(log) = log.as_mut() else {
        return Ok(());
    };
    let mut all = json!({ "k": kind, "t": log.now() });
    if let (Some(all), Some(value)) = (all.as_object_mut(), value.as_object()) {
        all.extend(value.clone());
    }
    let mut text = Vec::new();
    line(&mut text, &all)?;
    log.file.write_all(&text)
}

/// Writes out the window under way and closes the log.
pub fn stop() {
    let _ = flush();
    ON.store(false, Ordering::Relaxed);
    *lock(&STATS) = None;
    *lock(&LOG) = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{count, span_of, took, took_since};
    use std::time::Duration;

    /// The one test that opens a log: there is only one at a time.
    #[test]
    fn a_log_holds_its_session_windows_and_spans() {
        let dir = std::env::temp_dir().join(format!("buddy-perf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for old in ["1", "2", "3"] {
            fs::write(dir.join(format!("{old}.jsonl")), "").unwrap();
        }

        // Nothing is timed before the log opens, a span already running included.
        let early = span("early");
        let path = start(&dir, "4", 2, &json!({ "commit": "abc" })).unwrap();
        drop(early);
        {
            let _outer = span("outer");
            {
                let _inner = span_of("inner", "gold").size((4, 3));
                std::thread::sleep(Duration::from_millis(8));
            }
        }
        took("wait", "gold", Duration::from_millis(3));
        took_since("age", "gold", 0);
        count("skipped", "gold");
        // A span left open by a panic isn't its next sibling's parent.
        let _ = std::panic::catch_unwind(|| {
            let _outer = span("outer");
            std::mem::forget(span("lost"));
            std::panic::resume_unwind(Box::new(()));
        });
        let fight = Context {
            round: Some("3-2".into()),
            scene: Some("fight".into()),
            panel: false,
        };
        assert!(context(fight.clone(), 0.0).unwrap());
        assert!(!context(fight, 0.0).unwrap(), "nothing changed");
        write("match", &json!({ "cause": "new" })).unwrap();
        stop();
        drop(span("late"));

        let lines: Vec<Value> = fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let of = |k: &str| lines.iter().filter(|l| l["k"] == k).collect::<Vec<_>>();
        assert_eq!(lines[0]["k"], "session");
        assert_eq!(lines[0]["commit"], "abc");
        assert_eq!(
            of("window").len(),
            2,
            "one per change of context, and the last"
        );
        assert_eq!(of("window")[1]["round"], "3-2");
        assert_eq!(of("match").len(), 1);
        assert_eq!(of("count")[0]["n"], 1);

        let sums = of("sum");
        let named = |n: &str| sums.iter().find(|s| s["span"] == n).copied();
        assert!(named("early").is_none() && named("late").is_none());
        let inner = named("inner").unwrap();
        assert_eq!(
            (&inner["in"], &inner["tag"]),
            (&json!("outer"), &json!("gold"))
        );
        let outer = named("outer").unwrap();
        assert_eq!(outer["n"], 2);
        assert!(outer["in"].is_null());
        assert!(outer["wall_ms"].as_f64() >= inner["wall_ms"].as_f64());
        assert!(outer["self_ms"].as_f64() < outer["wall_ms"].as_f64());
        assert!(named("wait").unwrap()["cpu_ms"].is_null());
        // Since 1970.
        assert!(named("age").unwrap()["max_ms"].as_f64() > Some(1.7e12));
        let slow = of("slow");
        assert!(
            slow.iter()
                .any(|s| s["span"] == "inner" && s["px"] == json!([4, 3]))
        );

        let mut kept: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        kept.sort();
        assert_eq!(kept, ["3.jsonl", "4.jsonl"]);
        let _ = fs::remove_dir_all(&dir);
    }
}
