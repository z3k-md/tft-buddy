//! What the looks at one unit say, weighed together: any one of them can be wrong.

use crate::sight::{ENOUGH, Look, Sight};

/// Looks closer together than this count for less, as they show the same thing: each by the time since
/// the one before. So however often a unit is looked at, a second of it counts the same.
const APART_MS: f32 = 1_000.0;
/// Looks remembered: past this, the older count for half.
const MOST: f32 = 60.0;

/// What the looks at one unit have said, the ones that couldn't name it too.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Looks {
    /// How much they count for, each by how long after the one before it came.
    pub count: f32,
    /// How near they were to each direction sight knows, added up.
    near: Vec<f32>,
    /// How many there were.
    pub taken: u32,
    /// When the last one was, Unix ms.
    last_ms: Option<u64>,
    /// Whether one look is as good as many: the unit wasn't seen landing or in the hand, but stood
    /// there as the board came into sight.
    settled_in: bool,
    /// Who they say it is.
    name: Option<String>,
    /// Whether any of them named someone by itself.
    pub named: bool,
    /// Whether another look or two could name it.
    pub unsettled: bool,
}

impl Looks {
    pub fn new(settled_in: bool) -> Self {
        Looks {
            settled_in,
            ..Looks::default()
        }
    }

    pub fn add(&mut self, look: &Look, t_ms: u64) {
        self.named |= look.champion().is_some();
        let since = self
            .last_ms
            .map_or(APART_MS, |last| t_ms.saturating_sub(last) as f32);
        let counts = (since / APART_MS).min(1.0);
        self.last_ms = Some(t_ms);
        self.near.resize(look.near.len(), 0.0);
        for (sum, near) in self.near.iter_mut().zip(look.cosines()) {
            *sum += near * counts;
        }
        self.count += counts;
        self.taken += 1;
        if self.count > MOST {
            self.count /= 2.0;
            self.near.iter_mut().for_each(|sum| *sum /= 2.0);
        }
        let mean = self.mean();
        let sight = Sight::shared();
        let count = if self.settled_in { ENOUGH } else { self.count };
        self.name = sight.settle(&mean, count).map(str::to_owned);
        self.unsettled = sight.unsettled(&mean, count);
    }

    /// These and one more.
    pub fn with(&self, look: &Look, t_ms: u64) -> Self {
        let mut looks = self.clone();
        looks.add(look, t_ms);
        looks
    }

    /// How near they were to each direction, on average.
    pub fn mean(&self) -> Vec<f32> {
        self.near.iter().map(|sum| sum / self.count).collect()
    }

    /// Who they say it is, all together. A lookalike sight doesn't know is like a champion now and
    /// then, but not look after look.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}
