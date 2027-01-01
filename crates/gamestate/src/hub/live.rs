//! The state as the lanes leave it, and what decides whether a reading still counts.
//!
//! A reading counts while the epoch its cut was captured in lasts, and until the gate closes its
//! region: one that runs across a restart, a new match or a covered board is dropped whole.

use std::sync::{Arc, Condvar};
use std::time::{Duration, Instant};

use super::lane::LastRead;
use crate::cut::Region;
use crate::gate::{Scene, Verdict};
use crate::known::Outcome;
use crate::matches::{Cause, Epoch, Generation, MatchWatch};
use crate::state::{Fresh, GameState, ShopSlot};

#[derive(Default)]
pub(super) struct Live {
    pub state: GameState,
    pub news: News,
    /// The newest epoch that began with a capture restart.
    restart_generation: Generation,
    pub watch: MatchWatch,
    /// The game process of the current run.
    pub pid: Option<u32>,
    /// When the gate last closed each region in this run, Unix ms, by `region as usize`.
    closed_ms: [Option<u64>; Region::ALL.len()],
    /// When the newest frame of a fight was captured in this run, Unix ms.
    pub fight_ms: Option<u64>,
    /// The newest frame let the shop through: a read of it from outside counts.
    pub shop_open: bool,
    /// The last such read taken, until the shop is out of sight.
    pub shop_read: Option<(Vec<ShopSlot>, LastRead)>,
}

/// How often the state has come to say something else of the match than it did, and who waits for
/// it to ([`super::Hub::wait`]).
#[derive(Default)]
pub(super) struct News {
    pub count: u64,
    pub told: Arc<Condvar>,
}

impl News {
    fn raise(&mut self) {
        self.count += 1;
        self.told.notify_all();
    }
}

impl Live {
    pub fn generation(&self) -> Generation {
        self.state.epoch.generation
    }

    /// Whether the capture restarted after the epoch `generation` began.
    pub fn restarted_since(&self, generation: Generation) -> bool {
        self.restart_generation > generation
    }

    /// Starts the epoch `generation` of a new run of the capture.
    pub fn restart(&mut self, generation: Generation, pid: Option<u32>, watch: MatchWatch) {
        self.news.raise();
        *self = Self {
            state: GameState {
                epoch: Epoch {
                    generation,
                    cause: Cause::Restart,
                },
                ..GameState::default()
            },
            news: std::mem::take(&mut self.news),
            restart_generation: generation,
            watch,
            pid,
            ..Self::default()
        };
    }

    /// The gate said this of a frame captured at `t_ms`.
    pub fn judged(&mut self, verdict: Verdict, t_ms: u64) {
        if self.state.scene != verdict.scene {
            self.news.raise();
        }
        (self.state.scene, self.state.scene_ms) = (verdict.scene, t_ms);
        if verdict.scene == Scene::Fight {
            self.fight_ms = Some(t_ms);
        }
        self.shop_open = verdict.opens(Region::Shop);
        if !self.shop_open {
            self.shop_read = None;
        }
    }

    /// The gate closed `region` in a frame captured at `t_ms`: a cut from before is of something now
    /// out of sight.
    pub fn close(&mut self, region: Region, t_ms: u64) {
        self.closed_ms[region as usize] = Some(t_ms);
        self.state.out_of_sight(region);
    }

    /// Whether a cut of `region` captured at `t_ms`, in epoch `generation`, still counts.
    pub fn counts(&self, generation: Generation, region: Region, t_ms: u64) -> bool {
        let closed = self.closed_ms[region as usize];
        self.generation() == generation && closed.is_none_or(|closed| t_ms > closed)
    }

    /// Notes that a region looked as when it was last read, in a frame captured at `t_ms`.
    pub fn unchanged(&mut self, region: Region, t_ms: u64) {
        buddy_perf::count("lane.unchanged", region.name());
        self.state.still(region, t_ms);
        let lane = self.state.lanes.entry(region).or_default();
        lane.seen_ms = t_ms;
        lane.skipped += 1;
    }

    /// Takes in what was read of a cut, and tells those who wait if it's news.
    pub fn take(&mut self, fresh: Fresh) -> Taken {
        let (region, t_ms) = (fresh.reading.region(), fresh.t_ms);
        let new_match = fresh.new_match.is_some();
        if new_match {
            self.shop_read = None;
        }
        let before = self.state.since(region);
        let stood = (region == Region::Board).then(|| self.state.placed());
        let doubt = self.state.take(fresh);
        let after = self.state.since(region);
        let outcomes = before.iter().zip(&after).map(|(was, is)| is.after(was));
        let taken = Taken {
            region,
            t_ms,
            doubt,
            outcomes: outcomes.collect(),
        };
        if taken.changed() {
            let lane = self.state.lanes.entry(region).or_default();
            lane.landed = Some(Instant::now());
        }
        // What has no field of its own (a tooltip, the loading screen) is news each time it's read.
        if new_match
            || taken.changed()
            || taken.outcomes.is_empty()
            || stood.is_some_and(|stood| stood != self.state.placed())
        {
            self.news.raise();
        }
        taken
    }

    /// The regions on screen that were seen since they came, and when each last was, Unix ms. The
    /// passing ones are left out: they go without the gate closing them.
    pub fn on_screen(&self) -> Vec<(Region, u64)> {
        let lasting = |region: &Region| !Region::PASSING.contains(region);
        let seen = |region: Region| {
            let seen_ms = self.state.lanes.get(&region)?.seen_ms;
            let closed = self.closed_ms[region as usize];
            closed
                .is_none_or(|closed| seen_ms > closed)
                .then_some((region, seen_ms))
        };
        Region::ALL
            .into_iter()
            .filter(lasting)
            .filter_map(seen)
            .collect()
    }
}

/// What came of a reading the state took in.
pub(super) struct Taken {
    region: Region,
    t_ms: u64,
    /// It left a field in doubt.
    pub doubt: bool,
    /// What it did to each of its region's fields.
    outcomes: Vec<Outcome>,
}

impl Taken {
    fn changed(&self) -> bool {
        let changed = |o: &Outcome| matches!(o, Outcome::Changed | Outcome::Seconded(_));
        self.outcomes.iter().any(changed)
    }

    /// Puts it in the performance log. `moved` says that the region looked unlike when it was last read.
    pub fn log(&self, moved: bool) {
        if !buddy_perf::on() {
            return;
        }
        let region = self.region.name();
        buddy_perf::took_since("state.read", region, self.t_ms);
        for outcome in &self.outcomes {
            match *outcome {
                Outcome::Doubted => buddy_perf::count("state.doubted", region),
                Outcome::Seconded(first) => {
                    let took = Duration::from_millis(self.t_ms.saturating_sub(first));
                    buddy_perf::took("state.seconded", region, took);
                }
                Outcome::Same | Outcome::Changed => {}
            }
        }
        if moved && !self.outcomes.is_empty() {
            buddy_perf::count("lane.moved", region);
            if self.outcomes.iter().all(|o| *o == Outcome::Same) {
                buddy_perf::count("lane.moved_for_nothing", region);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipelines::board::instruments::Instrument;
    use crate::pipelines::board::{Phase, RoundKind};
    use crate::state::{BoardRead, Reading, Spot};

    #[test]
    fn an_instrument_that_moved_is_news() {
        let mut live = Live::default();
        let mut news = |column, t_ms| {
            let spot = Spot::Hex { row: 1, column };
            let board = BoardRead {
                t_ms,
                instruments: Some(vec![Instrument { spot, band: 2 }]),
                ..BoardRead::default()
            };
            let reading = Reading::Board {
                board: Some(board),
                phase: Phase::Planning,
                round: RoundKind::Unknown,
            };
            let before = live.news.count;
            live.take(Fresh::new(reading, t_ms, 0.0, &mut MatchWatch::default()));
            live.news.count > before
        };
        assert!(news(1, 1_000));
        assert!(!news(1, 1_100));
        assert!(news(2, 1_200));
    }

    #[test]
    fn only_what_is_on_screen_has_an_age() {
        let mut live = Live::default();
        assert!(live.on_screen().is_empty(), "nothing seen yet");
        for (region, seen_ms) in [
            (Region::Board, 70),
            (Region::Level, 90),
            (Region::UnitTip, 90),
        ] {
            let lane = live.state.lanes.entry(region).or_default();
            lane.seen_ms = seen_ms;
        }
        // The board was covered at 80, and hasn't been read since.
        live.close(Region::Board, 80);
        assert_eq!(live.on_screen(), [(Region::Level, 90)]);
        live.state.lanes.entry(Region::Board).or_default().seen_ms = 95;
        assert_eq!(live.on_screen(), [(Region::Level, 90), (Region::Board, 95)]);
    }
}
