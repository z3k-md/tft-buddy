//! The calls of one window, summed up.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::Tag;
use crate::spread::Spread;

/// A call is worth a line of its own past this, and past [`STANDS_OUT`] times the usual.
const SLOW: Duration = Duration::from_millis(5);
const STANDS_OUT: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    pub name: &'static str,
    pub tag: Tag,
    /// The span it ran inside.
    pub parent: Option<(&'static str, Tag)>,
}

#[derive(Debug, Clone, Copy)]
pub struct Call {
    pub started: Instant,
    pub wall: Duration,
    /// Less what its children took.
    pub self_wall: Duration,
    /// Its thread's CPU cycles, all and less its children's; `None` when only the clock was read.
    pub cycles: Option<(u64, u64)>,
    pub size: Option<(u32, u32)>,
}

/// One key's calls.
struct Calls {
    wall: Duration,
    spread: Spread,
    self_wall: Duration,
    cycles: Option<(u64, u64)>,
    worst: Call,
    /// The thread the worst ran on.
    thread: String,
}

#[derive(Default)]
pub struct Stats {
    calls: HashMap<Key, Calls>,
    counts: HashMap<(&'static str, &'static str), u64>,
}

#[derive(Debug, Serialize)]
pub struct Sum {
    k: &'static str,
    t: f64,
    span: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    tag: Tag,
    #[serde(rename = "in", skip_serializing_if = "Option::is_none")]
    parent: Option<String>,
    n: usize,
    wall_ms: f64,
    self_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    cpu_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    self_cpu_ms: Option<f64>,
    max_ms: f64,
    /// How the clock times are spread ([`Spread::pairs`]).
    h: Vec<u32>,
}

#[derive(Debug, Serialize)]
pub struct Slow {
    k: &'static str,
    /// When it began.
    t: f64,
    span: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    tag: Tag,
    #[serde(rename = "in", skip_serializing_if = "Option::is_none")]
    parent: Option<String>,
    wall_ms: f64,
    self_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    cpu_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    px: Option<(u32, u32)>,
    thread: String,
}

#[derive(Debug, Serialize)]
pub struct Count {
    k: &'static str,
    t: f64,
    name: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    tag: &'static str,
    n: u64,
}

/// A window's lines.
#[derive(Debug, Default)]
pub struct Summary {
    /// The costliest first.
    pub sums: Vec<Sum>,
    pub slow: Vec<Slow>,
    pub counts: Vec<Count>,
}

impl Stats {
    pub fn add(&mut self, key: Key, call: Call) {
        let thread = || {
            std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_owned()
        };
        let calls = self.calls.entry(key).or_insert_with(|| Calls {
            wall: Duration::ZERO,
            spread: Spread::default(),
            self_wall: Duration::ZERO,
            cycles: None,
            worst: call,
            thread: thread(),
        });
        calls.wall += call.wall;
        calls.spread.add(call.wall);
        calls.self_wall += call.self_wall;
        if let Some((all, own)) = call.cycles {
            let sum = calls.cycles.get_or_insert((0, 0));
            sum.0 += all;
            sum.1 += own;
        }
        if call.wall > calls.worst.wall {
            calls.worst = call;
            calls.thread = thread();
        }
    }

    pub fn count(&mut self, name: &'static str, tag: &'static str) {
        *self.counts.entry((name, tag)).or_default() += 1;
    }

    /// The lines of a window that ended at `t`, in a log that began at `began`.
    pub fn summary(self, t: f64, began: Instant, cycles_per_ms: Option<f64>) -> Summary {
        let cpu = |cycles: u64| cycles_per_ms.map(|per| round(cycles as f64 / per));
        let mut out = Summary::default();
        for (key, c) in self.calls {
            let n = c.spread.n();
            let parent = key.parent.map(|(name, tag)| match tag.as_ref() {
                "" => name.to_owned(),
                tag => format!("{name}:{tag}"),
            });
            let w = c.worst;
            if w.wall >= SLOW && (n == 1 || w.wall >= c.spread.median() * STANDS_OUT) {
                out.slow.push(Slow {
                    k: "slow",
                    t: round(w.started.saturating_duration_since(began).as_secs_f64()),
                    span: key.name,
                    tag: key.tag.clone(),
                    parent: parent.clone(),
                    wall_ms: ms(w.wall),
                    self_ms: ms(w.self_wall),
                    cpu_ms: w.cycles.and_then(|(all, _)| cpu(all)),
                    px: w.size,
                    thread: c.thread,
                });
            }
            out.sums.push(Sum {
                k: "sum",
                t,
                span: key.name,
                tag: key.tag,
                parent,
                n,
                wall_ms: ms(c.wall),
                self_ms: ms(c.self_wall),
                cpu_ms: c.cycles.and_then(|(all, _)| cpu(all)),
                self_cpu_ms: c.cycles.and_then(|(_, own)| cpu(own)),
                max_ms: ms(w.wall),
                h: c.spread.pairs(),
            });
        }
        out.sums.sort_by(|a, b| {
            let cost = |s: &Sum| s.self_cpu_ms.unwrap_or(0.0);
            cost(b)
                .total_cmp(&cost(a))
                .then(b.wall_ms.total_cmp(&a.wall_ms))
        });
        out.slow.sort_by(|a, b| a.t.total_cmp(&b.t));
        out.counts = self
            .counts
            .into_iter()
            .map(|((name, tag), n)| Count {
                k: "count",
                t,
                name,
                tag,
                n,
            })
            .collect();
        out.counts.sort_by_key(|c| (c.name, c.tag));
        out
    }
}

/// To the microsecond (or, of seconds, the millisecond).
pub fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn ms(d: Duration) -> f64 {
    round(d.as_secs_f64() * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(began: Instant, wall_ms: u64, self_ms: u64) -> Call {
        Call {
            started: began + Duration::from_secs(1),
            wall: Duration::from_millis(wall_ms),
            self_wall: Duration::from_millis(self_ms),
            cycles: Some((wall_ms * 10, self_ms * 10)),
            size: Some((4, 3)),
        }
    }

    fn key(name: &'static str) -> Key {
        Key {
            name,
            tag: "gold".into(),
            parent: Some(("frame", "".into())),
        }
    }

    #[test]
    fn a_window_sums_its_calls_and_keeps_the_one_that_stood_out() {
        let began = Instant::now();
        let mut stats = Stats::default();
        for wall in [2, 2, 2, 20] {
            stats.add(key("read"), call(began, wall, 1));
        }
        // Slow every time: nothing stands out.
        for _ in 0..3 {
            stats.add(key("steady"), call(began, 9, 9));
        }
        for wall in [2, 20] {
            stats.add(key("twice"), call(began, wall, 0));
        }
        stats.count("skipped", "gold");
        stats.count("skipped", "gold");
        let out = stats.summary(10.0, began, Some(10.0));

        assert_eq!(out.sums[0].span, "steady", "the costliest first");
        let read = &out.sums[1];
        assert_eq!((read.n, read.wall_ms, read.self_ms), (4, 26.0, 4.0));
        assert_eq!((read.cpu_ms, read.self_cpu_ms), (Some(26.0), Some(4.0)));
        assert_eq!((read.max_ms, &read.h[..]), (20.0, &[71, 3, 97, 1][..]));
        assert_eq!(read.parent.as_deref(), Some("frame"));
        let mut slow: Vec<_> = out.slow.iter().map(|s| (s.span, s.t)).collect();
        slow.sort_by_key(|s| s.0);
        assert_eq!(slow, [("read", 1.0), ("twice", 1.0)]);
        assert_eq!((out.counts.len(), out.counts[0].n), (1, 2));
    }

    #[test]
    fn a_line_leaves_out_what_isnt_there() {
        let began = Instant::now();
        let mut stats = Stats::default();
        let wait = Call {
            cycles: None,
            size: None,
            ..call(began, 1, 1)
        };
        stats.add(
            Key {
                name: "wait",
                tag: "".into(),
                parent: None,
            },
            wait,
        );
        let out = stats.summary(10.0, began, Some(10.0));
        assert_eq!(
            serde_json::to_string(&out.sums[0]).unwrap(),
            r#"{"k":"sum","t":10.0,"span":"wait","n":1,"wall_ms":1.0,"self_ms":1.0,"max_ms":1.0,"h":[63,1]}"#
        );
    }
}
