//! How long units took to get a name, and how many looks, for the performance log.

use std::time::Duration;

use super::Units;

impl Units {
    /// Logs the units named since it was last called: how long after they came, and after how many
    /// looks. `t_ms` is when the board that did it was captured.
    pub(crate) fn log_names(&mut self, t_ms: u64) {
        for (how, took, looks) in self.newly_named(t_ms) {
            buddy_perf::took("unit.to_name", how, took);
            let looks = match looks {
                0 => "0",
                1 => "1",
                2 => "2",
                3 => "3",
                4..=9 => "4 to 9",
                _ => "10 or more",
            };
            buddy_perf::count("unit.looks_to_name", looks);
        }
    }

    /// Each unit once, as it has a name: what gave it, how long that took, and how many looks.
    pub(super) fn newly_named(&mut self, t_ms: u64) -> Vec<(&'static str, Duration, u32)> {
        let mut new = Vec::new();
        for tracked in &mut self.tracked {
            let how = match tracked.name() {
                None => continue,
                id if id == tracked.pictured() => "looks",
                id if id == tracked.bought.as_deref() => "shop",
                Some(_) => "list",
            };
            if !std::mem::replace(&mut tracked.logged, true) {
                let took = Duration::from_millis(t_ms.saturating_sub(tracked.came.t_ms));
                new.push((how, took, tracked.seen.taken));
            }
        }
        new
    }
}
