//! Dev builds: a log of what the readers would have ticked off by themselves, beside what the
//! player ticked off by hand, in [`FILE`] beside the other things dev builds collect. It changes nothing on screen.
//!
//! A [`StarWatch`] works out which champion a buy starred up from the shop read and the
//! live match's units. This writes a line of JSON for each thing it takes to judge that:
//! a match starting, a card bought, a star-up called sure or unclear, and a tick box ticked or
//! unticked. `bun scripts/star-log.ts` sums it up. Champions and counts only, and it never leaves
//! the machine.

use std::io::Write;
use std::path::PathBuf;

use buddy_match::{Buy, Latest, MatchState, ShopSlot, StarUp, StarWatch, Stars, Unit};
use buddy_planner::{ShopFrame, SlotKind, Wanted};
use serde::Serialize;

pub const FILE: &str = "star-log.jsonl";
/// How recently the units and the round must have been seen to count as what is so now.
const CURRENT_MS: u64 = 1_000;

#[derive(Serialize)]
struct Line<'a> {
    t_ms: u64,
    #[serde(flatten)]
    event: Event<'a>,
}

#[derive(Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum Event<'a> {
    /// A new match, or the app's start.
    Match,
    Buy {
        unit_ids: &'a [String],
    },
    StarUp {
        #[serde(flatten)]
        said: &'a StarUp,
        /// The champion is in the plan and not ticked off: a tick would have changed the marks.
        marked: bool,
        /// The round, like "4-2"; null when it wasn't seen by then.
        round: Option<String>,
    },
    /// The player ticked a champion off, or took it back.
    Tick {
        unit_id: &'a str,
        done: bool,
    },
}

pub struct StarLog {
    path: PathBuf,
    watch: StarWatch,
    /// A write failed and was logged: once is enough.
    warned: bool,
}

impl StarLog {
    pub fn new(path: PathBuf, now_ms: u64) -> StarLog {
        let mut log = StarLog {
            path,
            watch: StarWatch::new(),
            warned: false,
        };
        log.write(now_ms, Event::Match);
        log
    }

    pub fn new_match(&mut self, t_ms: u64) {
        self.watch = StarWatch::new();
        self.write(t_ms, Event::Match);
    }

    pub fn shop(&mut self, frame: &ShopFrame) {
        if !frame.visible {
            return;
        }
        let slots = frame.slots.each_ref().map(|slot| match slot.kind {
            SlotKind::Empty => ShopSlot::Empty,
            _ => ShopSlot::Card {
                unit_ids: slot.candidate_ids.clone(),
            },
        });
        let changed = frame.slots.each_ref().map(|slot| slot.changed);
        for Buy { unit_ids, t_ms, .. } in self.watch.shop(&slots, changed, frame.t_ms) {
            self.write(
                t_ms,
                Event::Buy {
                    unit_ids: &unit_ids,
                },
            );
        }
    }

    pub fn tick(&mut self, unit_id: &str, done: bool, t_ms: u64) {
        self.write(t_ms, Event::Tick { unit_id, done });
    }

    /// Takes what's known of the match at `now_ms`: its units, if they were just seen.
    pub fn state(&mut self, state: &MatchState, wanted: &Wanted, now_ms: u64) {
        let current = now_ms.saturating_sub(CURRENT_MS);
        let Some((stars, t_ms)) = state.units.as_ref().and_then(|u| counted(u, current)) else {
            return;
        };
        let Some(said) = self.watch.board(stars, t_ms) else {
            return;
        };
        let marked = matches!(&said, StarUp::Sure { unit_id, .. } if wanted.contains(unit_id));
        let round = state
            .stage
            .and_then(|s| s.since(current).copied())
            .map(|s| s.to_string());
        log::info!("star log: {said:?}");
        self.write(
            t_ms,
            Event::StarUp {
                said: &said,
                marked,
                round,
            },
        );
    }

    fn write(&mut self, t_ms: u64, event: Event<'_>) {
        let result = serde_json::to_string(&Line { t_ms, event })
            .map_err(std::io::Error::other)
            .and_then(|line| {
                // The first run's folder isn't there yet.
                if let Some(dir) = self.path.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                let mut file = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&self.path)?;
                writeln!(file, "{line}")
            });
        if let Err(e) = result
            && !std::mem::replace(&mut self.warned, true)
        {
            log::warn!("couldn't write {}: {e}", self.path.display());
        }
    }
}

/// The player's units by star level, and when they were last seen so; `None` when that was
/// before `current_ms`, or a star isn't known.
fn counted(units: &Latest<Vec<Unit>>, current_ms: u64) -> Option<(Stars, u64)> {
    let stars = Stars::count(units.since(current_ms)?.iter().map(|u| u.star))?;
    Some((stars, units.as_of_ms))
}

#[cfg(test)]
mod tests {
    use super::*;
    use buddy_match::Spot;

    #[test]
    fn only_current_units_with_every_star_known_are_counted() {
        let units = |stars: &[Option<u8>]| Latest {
            value: (0..)
                .zip(stars)
                .map(|(slot, &star)| Unit {
                    unit_id: None,
                    star,
                    spot: Spot::Bench(slot),
                })
                .collect(),
            as_of_ms: 5,
        };
        let counts = Stars {
            one: 2,
            two: 1,
            three: 1,
        };
        let all = [Some(1), Some(1), Some(2), Some(3)];
        assert_eq!(counted(&units(&all), 5), Some((counts, 5)));
        // Held through a fight: known, but not a sighting.
        assert_eq!(counted(&units(&all), 6), None);
        assert_eq!(counted(&units(&[Some(1), None]), 5), None);
    }

    #[test]
    fn a_card_gone_from_a_hidden_shop_is_no_buy() {
        let card = |kind, ids: &[&str]| buddy_planner::ShopSlot {
            kind,
            candidate_ids: ids.iter().map(|id| id.to_string()).collect(),
            confidence: 1.0,
            changed: false,
            rect: buddy_planner::NormRect {
                x: 0.0,
                y: 0.0,
                w: 0.1,
                h: 0.1,
            },
            traits: None,
            confirmed: true,
        };
        let shop = |t_ms, visible, slot: &buddy_planner::ShopSlot| ShopFrame {
            epoch: 1,
            seq: t_ms,
            t_ms,
            visible,
            slots: std::array::from_fn(|_| slot.clone()),
        };
        let (jinx, empty) = (
            card(SlotKind::Resolved, &["DA_Jinx19"]),
            card(SlotKind::Empty, &[]),
        );
        let path = std::env::temp_dir().join(format!("buddy-star-shop-{}", std::process::id()));
        let mut log = StarLog::new(path.clone(), 1);
        log.shop(&shop(100, true, &jinx));
        log.shop(&shop(150, false, &empty));
        let lines = || std::fs::read_to_string(&path).unwrap().lines().count();
        assert_eq!(lines(), 1, "only the match starting");
        log.shop(&shop(200, true, &empty));
        assert_eq!(lines(), 6, "and each of the five cards");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn every_line_is_json_with_its_event() {
        let dir = std::env::temp_dir().join(format!("buddy-star-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        let mut log = StarLog::new(path.clone(), 1);
        log.tick("DA_Jinx19", true, 2);
        log.write(
            3,
            Event::StarUp {
                said: &StarUp::Sure {
                    unit_id: "DA_Jinx19".into(),
                    star: 2,
                    before: Stars::default(),
                    after: Stars::default(),
                },
                marked: true,
                round: Some("4-2".into()),
            },
        );
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let lines: Vec<serde_json::Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines[0], serde_json::json!({"t_ms": 1, "event": "match"}));
        assert_eq!(
            lines[1],
            serde_json::json!({"t_ms": 2, "event": "tick", "unit_id": "DA_Jinx19", "done": true})
        );
        let up = &lines[2];
        assert_eq!(
            (&up["event"], &up["verdict"]),
            (&"star_up".into(), &"sure".into())
        );
        assert_eq!(
            (&up["unit_id"], &up["star"], &up["round"]),
            (&"DA_Jinx19".into(), &2.into(), &"4-2".into())
        );
    }
}
