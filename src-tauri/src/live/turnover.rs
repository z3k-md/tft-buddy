//! Times how long it takes to read the names of cards that changed, for the performance log.

use std::time::{Duration, SystemTime};

use buddy_vision::layout::SHOP_SLOTS;
use buddy_vision::shop::ShopRead;

#[derive(Default)]
pub struct Turnover {
    names: [String; SHOP_SLOTS],
    turning: Option<Turning>,
}

/// Cards changing, until they've been still for [`Turnover::STILL`] reads.
struct Turning {
    /// The first frame of it was captured then.
    began: SystemTime,
    cards: [bool; SHOP_SLOTS],
    /// When the last name to change was out.
    named: Option<SystemTime>,
    still: u32,
}

impl Turnover {
    const STILL: u32 = 3;

    pub fn log(&mut self, read: &ShopRead, captured_at: SystemTime) {
        if !buddy_perf::on() {
            *self = Self::default();
            return;
        }
        if let Some((cards, took)) = self.see(read, captured_at, SystemTime::now()) {
            // A roll changes them all, and a card bought only its own.
            let tag = if cards > 1 { "roll" } else { "card" };
            buddy_perf::took("shop.change_to_names", tag, took);
        }
    }

    /// Takes in a read that was done at `now`. How many cards changed, and how long it took to name
    /// them, once that's over.
    fn see(
        &mut self,
        read: &ShopRead,
        captured_at: SystemTime,
        now: SystemTime,
    ) -> Option<(usize, Duration)> {
        if !read.visible {
            self.turning = None;
            self.names = Default::default();
            return None;
        }
        let changed = read.cards.each_ref().map(|c| c.changed);
        if changed.contains(&true) {
            let turning = self.turning.get_or_insert(Turning {
                began: captured_at,
                cards: changed,
                named: None,
                still: 0,
            });
            turning.still = 0;
            for (all, new) in turning.cards.iter_mut().zip(changed) {
                *all |= new;
            }
        }
        let mut new_names = false;
        for (name, card) in self.names.iter_mut().zip(&read.cards) {
            if *name != card.name {
                name.clone_from(&card.name);
                new_names = true;
            }
        }
        let turning = self.turning.as_mut()?;
        if new_names {
            turning.named = Some(now);
        }
        if !changed.contains(&true) {
            turning.still += 1;
        }
        if turning.still < Self::STILL {
            return None;
        }
        let over = self.turning.take()?;
        let cards = over.cards.iter().filter(|c| **c).count();
        Some((cards, between(over.began, over.named?)))
    }
}

/// Nothing when the system's clock was set back between them.
fn between(from: SystemTime, to: SystemTime) -> Duration {
    to.duration_since(from).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A roll is timed from its first frame to its last new name, and a card that only lit up isn't.
    #[test]
    fn a_roll_is_timed_to_its_last_name() {
        let at = |ms| SystemTime::UNIX_EPOCH + Duration::from_millis(ms);
        let shop = |names: [&str; SHOP_SLOTS], changed: [bool; SHOP_SLOTS]| ShopRead {
            visible: true,
            cards: std::array::from_fn(|i| buddy_vision::shop::CardRead {
                name: names[i].into(),
                changed: changed[i],
                ..Default::default()
            }),
            ..Default::default()
        };
        let (old, new) = (["Jinx"; SHOP_SLOTS], ["Lux"; SHOP_SLOTS]);
        let (all, none) = ([true; SHOP_SLOTS], [false; SHOP_SLOTS]);
        let mut half = new;
        half[4] = "";
        let mut turnover = Turnover::default();
        let mut see = |names, changed, ms| turnover.see(&shop(names, changed), at(ms), at(ms + 5));
        for (names, changed, ms) in [
            (old, none, 0),
            (old, all, 100),
            (half, all, 116),
            (new, none, 133),
            (new, none, 150),
        ] {
            assert_eq!(see(names, changed, ms), None, "at {ms}");
        }
        // Captured at 100, and the last name out 5 ms after 133.
        let took = Duration::from_millis(38);
        assert_eq!(see(new, none, 166), Some((SHOP_SLOTS, took)));
        assert_eq!(see(new, all, 200), None);
        for ms in [216, 233, 250] {
            assert_eq!(see(new, none, ms), None, "the same names");
        }
    }
}
