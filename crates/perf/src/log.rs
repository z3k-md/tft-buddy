//! The log file: opened by [`start`], written a window at a time.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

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

/// One line: the fields of `head`, then those of `more` it hasn't got.
fn line_with(head: Value, more: &impl Serialize) -> io::Result<Vec<u8>> {
    let (Value::Object(mut fields), Value::Object(more)) = (head, serde_json::to_value(more)?)
    else {
        return Err(io::Error::other("a log line is made of fields"));
    };
    for (name, value) in more {
        fields.entry(name).or_insert(value);
    }
    let mut text = Vec::new();
    line(&mut text, &fields)?;
    Ok(text)
}

/// Opens a log named `name` in `dir`, keeping it and the newest others there, `keep` in all.
/// The fields of `about` go on its first line. A log already open is closed first.
pub fn start(dir: &Path, name: &str, keep: usize, about: &impl Serialize) -> io::Result<PathBuf> {
    stop();
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("{name}.jsonl"));
    let mut file = File::create(&path)?;
    prune(dir, keep);
    let session = json!({
        "k": "session",
        "cycles_per_ms": cycles_per_ms().map(f64::round),
        "span_ns": span_ns(),
    });
    file.write_all(&line_with(session, about)?)?;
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

/// What's on screen now. A change ends the window under way, unless it's shorter than
/// `least`: then the window goes on under the new one. Whether one ended.
pub fn context(now: Context, least: Duration) -> io::Result<bool> {
    if !on() {
        return Ok(false);
    }
    let long = match lock(&LOG).as_ref() {
        Some(log) if log.context != now => log.now() - log.window >= least.as_secs_f64(),
        _ => return Ok(false),
    };
    let ended = if long { flush() } else { Ok(()) };
    if let Some(log) = lock(&LOG).as_mut() {
        log.context = now;
    }
    ended.map(|()| long)
}

/// Adds a line of its own: `k`, `t`, and the fields of `value`.
pub fn write(kind: &str, value: &impl Serialize) -> io::Result<()> {
    let mut log = lock(&LOG);
    let Some(log) = log.as_mut() else {
        return Ok(());
    };
    let head = json!({ "k": kind, "t": log.now() });
    log.file.write_all(&line_with(head, value)?)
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

    /// There is only one log at a time.
    static ALONE: Mutex<()> = Mutex::new(());

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("buddy-perf-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn lines(log: &Path) -> Vec<Value> {
        let text = fs::read_to_string(log).unwrap();
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// The lines of a log open while `run` ran.
    fn logged(name: &str, run: impl FnOnce()) -> Vec<Value> {
        let _alone = lock(&ALONE);
        let dir = folder(name);
        let path = start(&dir, "1", 1, &json!({ "commit": "abc" })).unwrap();
        run();
        stop();
        let lines = lines(&path);
        let _ = fs::remove_dir_all(&dir);
        lines
    }

    fn of<'a>(lines: &'a [Value], kind: &str) -> Vec<&'a Value> {
        lines.iter().filter(|l| l["k"] == kind).collect()
    }

    fn sum<'a>(lines: &'a [Value], span: &str) -> &'a Value {
        let sums = of(lines, "sum");
        sums.into_iter().find(|s| s["span"] == span).unwrap()
    }

    #[test]
    fn only_what_starts_while_the_log_is_open_is_timed() {
        let _alone = lock(&ALONE);
        let dir = folder("open");
        let early = span("early");
        let path = start(&dir, "1", 1, &json!({})).unwrap();
        drop(early);
        stop();
        drop(span("late"));
        let kinds: Vec<Value> = lines(&path).iter().map(|l| l["k"].clone()).collect();
        assert_eq!(kinds, ["session", "window"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_oldest_logs_make_room() {
        let _alone = lock(&ALONE);
        let dir = folder("room");
        for old in ["1", "2", "3"] {
            fs::write(dir.join(format!("{old}.jsonl")), "").unwrap();
        }
        start(&dir, "4", 2, &json!({})).unwrap();
        stop();
        let kept = fs::read_dir(&dir).unwrap();
        let mut kept: Vec<_> = kept.map(|e| e.unwrap().file_name()).collect();
        kept.sort();
        assert_eq!(kept, ["3.jsonl", "4.jsonl"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_span_inside_another_is_its_child() {
        let lines = logged("child", || {
            let _outer = span("outer");
            let _inner = span_of("inner", "gold").size((4, 3));
            std::thread::sleep(Duration::from_millis(8));
        });
        let (outer, inner) = (sum(&lines, "outer"), sum(&lines, "inner"));
        assert!(outer["in"].is_null());
        assert_eq!(
            (&inner["in"], &inner["tag"]),
            (&json!("outer"), &json!("gold"))
        );
        assert!(outer["wall_ms"].as_f64() >= inner["wall_ms"].as_f64());
        assert!(outer["self_ms"].as_f64() < outer["wall_ms"].as_f64());
        let slow = of(&lines, "slow");
        let inner = slow.iter().find(|s| s["span"] == "inner").unwrap();
        assert_eq!(inner["px"], json!([4, 3]));
    }

    #[test]
    fn a_span_a_panic_left_open_is_no_parent_of_the_next() {
        let lines = logged("panic", || {
            let _ = std::panic::catch_unwind(|| {
                let _outer = span("outer");
                std::mem::forget(span("lost"));
                std::panic::resume_unwind(Box::new(()));
            });
            drop(span("next"));
        });
        assert!(sum(&lines, "outer")["in"].is_null() && sum(&lines, "next")["in"].is_null());
    }

    #[test]
    fn waits_and_counts_are_noted() {
        let lines = logged("waits", || {
            took("wait", "gold", Duration::from_millis(3));
            took_since("age", "gold", 0);
            count("skipped", "gold");
        });
        assert!(sum(&lines, "wait")["cpu_ms"].is_null());
        // Since 1970.
        assert!(sum(&lines, "age")["max_ms"].as_f64() > Some(1.7e12));
        assert_eq!(of(&lines, "count")[0]["n"], 1);
    }

    #[test]
    fn a_change_on_screen_ends_a_window_that_is_long_enough() {
        let on_screen = |round: &str| Context {
            round: Some(round.into()),
            ..Context::default()
        };
        let lines = logged("context", || {
            assert!(context(on_screen("3-1"), Duration::ZERO).unwrap());
            assert!(
                !context(on_screen("3-1"), Duration::ZERO).unwrap(),
                "no change"
            );
            assert!(!context(on_screen("3-2"), Duration::from_secs(60)).unwrap());
        });
        let rounds: Vec<&Value> = of(&lines, "window").iter().map(|w| &w["round"]).collect();
        assert_eq!(rounds, [&Value::Null, &json!("3-2")]);
    }

    #[test]
    fn a_line_of_the_apps_own_keeps_its_kind_and_has_fields() {
        let lines = logged("own", || {
            write("match", &json!({ "k": "sum", "cause": "new" })).unwrap();
            assert!(write("match", &json!("new")).is_err());
        });
        assert_eq!(
            (&lines[0]["k"], &lines[0]["commit"]),
            (&json!("session"), &json!("abc"))
        );
        let own = of(&lines, "match");
        assert_eq!((own.len(), &own[0]["cause"]), (1, &json!("new")));
    }
}
