//! How long what changed on screen takes to reach the features.

use std::collections::HashMap;

use buddy_gamestate::{GameState, Region};

#[derive(Default)]
pub struct News {
    /// When each region's value last changed, as the features were last told; none while no log is
    /// open.
    last: HashMap<Region, u64>,
}

impl News {
    /// The features have just been told `state`.
    pub fn told(&mut self, state: &GameState) {
        if !buddy_perf::on() {
            return self.last.clear();
        }
        for region in Region::ALL {
            let changed_ms = state.since(region).iter().map(|f| f.changed_ms).max();
            let Some(changed_ms) = changed_ms.filter(|&at| self.is_new(region, at)) else {
                continue;
            };
            buddy_perf::took_since("state.told", region.name(), changed_ms);
            // Of that, how long it lay in the state before they looked.
            let landed = state.lanes.get(region.name()).and_then(|l| l.landed);
            if let Some(landed) = landed {
                buddy_perf::took("state.waited", region.name(), landed.elapsed());
            }
        }
    }

    /// Whether they hadn't heard of it. What was there before the log is no news.
    fn is_new(&mut self, region: Region, changed_ms: u64) -> bool {
        let last = self.last.insert(region, changed_ms);
        changed_ms > 0 && last.is_some_and(|last| last != changed_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_news_once_and_not_when_the_log_opens() {
        let mut news = News::default();
        let mut hears = |at| news.is_new(Region::Level, at);
        assert!(!hears(500), "there before the log");
        assert!(!hears(500));
        assert!(hears(900));
        assert!(!hears(900));
        assert!(!hears(0), "forgotten");
        assert!(hears(1_200));
    }
}
