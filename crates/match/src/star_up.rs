//! Which champion a buy starred up, from two reads that must agree: the shop saw exactly one
//! champion bought, and the board's star counts then changed exactly as that star-up changes
//! them. Neither read is enough alone: the board counts stars but doesn't know whose they are,
//! and the shop knows who was bought but not how many copies the player held.
//!
//! No mark the player sees uses it: the screen reader names units by it, and dev builds log it beside
//! the champions the player ticks off by hand, to learn whether it could ever be trusted to. So it
//! is sure only when nothing else explains the change: two champions bought in it, a unit sold or a
//! gap in the reads is [`StarUp::Unclear`].
//!
//! The arithmetic: three copies make the next star. Buying `k` copies of one champion that make
//! its 2★ takes `3 - k` 1★ units off the board and bench and adds one 2★. When that 2★ is the
//! third, all three merge again: two 2★ fewer and one 3★ more.

use serde::{Deserialize, Serialize};

use crate::state::{SHOP_SLOTS, ShopSlot};

/// How long before a slot reads empty its champion may last have been read, for the emptying to
/// be a buy: the shop is looked at many times a second, so a longer gap hid something.
const CARD_FOR_MS: u64 = 1_000;
/// How long before, when every other slot still reads as it did: the shop hasn't turned over, so
/// the card that was there is the one bought.
const SAME_SHOP_MS: u64 = 5_000;
/// The board has settled when its counts stay the same over this many reads and this long.
const SETTLED_READS: u32 = 3;
const SETTLED_MS: u64 = 300;
/// How long after a buy the board is given to show it before a settled board counts as its result.
const LANDS_MS: u64 = 400;
/// How long it's given when nothing changed at all.
const GIVE_UP_MS: u64 = 1_500;
/// The longest between the board before and the board after: over a longer gap (a fight, a
/// carousel) units come and go unseen.
const MAX_GAP_MS: u64 = 5_000;

/// How many of the player's units, board and bench together, stand at each star level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Stars {
    pub one: u32,
    pub two: u32,
    pub three: u32,
}

impl Stars {
    /// Counts units by their stars; `None` when one's aren't known.
    pub fn count(units: impl IntoIterator<Item = Option<u8>>) -> Option<Stars> {
        let mut stars = Stars::default();
        for star in units {
            match star? {
                1 => stars.one += 1,
                2 => stars.two += 1,
                3 => stars.three += 1,
                _ => return None,
            }
        }
        Some(stars)
    }
}

/// A card bought: its slot went from this champion to empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Buy {
    /// The unit ids the card could be: one, or both Akalis.
    pub unit_ids: Vec<String>,
    /// The capture times of the last read with it and the first without, Unix ms.
    pub seen_ms: u64,
    pub t_ms: u64,
}

/// What became of the units after the buys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum StarUp {
    /// The buys starred this champion up to `star`, and nothing else happened.
    Sure {
        unit_id: String,
        star: u8,
        before: Stars,
        after: Stars,
    },
    /// Something starred up, but the counts or the buys leave room for doubt.
    Unclear {
        bought: Vec<Buy>,
        before: Stars,
        after: Stars,
    },
}

/// Follows the shop and the board of one match.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StarWatch {
    /// The card last read in each slot, until it's bought or the shop turns over.
    cards: [Option<Card>; SHOP_SLOTS],
    /// When the shop was last looked at, Unix ms.
    shop_ms: u64,
    /// Buys the board hasn't answered for yet.
    buys: Vec<Buy>,
    /// The last settled board with no buy waiting on it, and when it was last seen.
    before: Option<(Stars, u64)>,
    run: Option<Run>,
}

/// A card by the champions it could be, and when it was last read.
#[derive(Debug, Clone, PartialEq)]
struct Card {
    unit_ids: Vec<String>,
    seen_ms: u64,
}

/// Board reads in a row with the same counts.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    stars: Stars,
    from: u64,
    to: u64,
    reads: u32,
}

impl StarWatch {
    /// Takes the open shop as seen at `t_ms`, and returns the cards bought since the last time.
    /// `changed`: the slots that don't look as they did just before.
    pub fn shop(
        &mut self,
        slots: &[ShopSlot; SHOP_SLOTS],
        changed: [bool; SHOP_SLOTS],
        t_ms: u64,
    ) -> Vec<Buy> {
        if changed == [true; SHOP_SLOTS] {
            // A reroll: nothing left of the last shop was bought.
            self.cards = Default::default();
        }
        let card_for = if self.same_shop(slots) {
            SAME_SHOP_MS
        } else {
            CARD_FOR_MS
        };
        self.shop_ms = t_ms;
        let mut bought = Vec::new();
        for ((card, slot), changed) in self.cards.iter_mut().zip(slots).zip(changed) {
            if let Some(unit_ids) = slot.named() {
                *card = Some(Card {
                    unit_ids: unit_ids.to_vec(),
                    seen_ms: t_ms,
                });
            } else if *slot != ShopSlot::Empty {
                if changed {
                    // Another card was dealt here, and hasn't been made out.
                    *card = None;
                }
            } else if !changed
                && let Some(Card { unit_ids, seen_ms }) = card.take()
                && t_ms.saturating_sub(seen_ms) <= card_for
            {
                bought.push(Buy {
                    unit_ids,
                    seen_ms,
                    t_ms,
                });
            }
        }
        self.buys.extend(bought.iter().cloned());
        bought
    }

    /// The shop looked at `t_ms` as it did the last time: the cards read then are still there.
    pub fn shop_unchanged(&mut self, t_ms: u64) {
        let in_sight = |card: &&mut Card| card.seen_ms == self.shop_ms;
        for card in self.cards.iter_mut().flatten().filter(in_sight) {
            card.seen_ms = t_ms;
        }
        self.shop_ms = t_ms;
    }

    /// Whether the cards in sight are the ones last read there: at least two of them, and none
    /// another.
    fn same_shop(&self, slots: &[ShopSlot; SHOP_SLOTS]) -> bool {
        let mut named = self
            .cards
            .iter()
            .zip(slots)
            .filter_map(|(card, slot)| Some((card, slot.named()?)));
        named.clone().count() >= 2
            && named.all(|(card, ids)| card.as_ref().is_some_and(|c| c.unit_ids == ids))
    }

    /// Takes a planning board read at `t_ms` with every star on it read. Returns what the buys
    /// waiting on it did, once it has settled and only if something starred up.
    pub fn board(&mut self, stars: Stars, t_ms: u64) -> Option<StarUp> {
        let run = match self.run {
            // The same read again, or an older one.
            Some(run) if t_ms <= run.to => return None,
            Some(run) if run.stars == stars => Run {
                to: t_ms,
                reads: run.reads + 1,
                ..run
            },
            _ => Run {
                stars,
                from: t_ms,
                to: t_ms,
                reads: 1,
            },
        };
        self.run = Some(run);
        if run.reads < SETTLED_READS || run.to - run.from < SETTLED_MS {
            return None;
        }
        let Some(last_buy) = self.buys.iter().map(|b| b.t_ms).max() else {
            self.before = Some((stars, t_ms));
            return None;
        };
        let since = t_ms.saturating_sub(last_buy);
        let unchanged = self.before.is_some_and(|(before, _)| before == stars);
        if since < if unchanged { GIVE_UP_MS } else { LANDS_MS } {
            return None;
        }
        let bought = std::mem::take(&mut self.buys);
        let (before, seen) = self.before.replace((stars, t_ms))?;
        if stars.two <= before.two && stars.three <= before.three {
            return None;
        }
        let sure = (run.from.saturating_sub(seen) <= MAX_GAP_MS)
            .then(|| starred(&bought, before, stars))
            .flatten();
        Some(match sure {
            Some((unit_id, star)) => StarUp::Sure {
                unit_id,
                star,
                before,
                after: stars,
            },
            None => StarUp::Unclear {
                bought,
                before,
                after: stars,
            },
        })
    }
}

/// The champion and star level when the buys were all of one champion and its star-up alone
/// explains every count.
fn starred(bought: &[Buy], before: Stars, after: Stars) -> Option<(String, u8)> {
    let [unit_id] = bought.first()?.unit_ids.as_slice() else {
        return None;
    };
    if bought.iter().any(|b| b.unit_ids != [unit_id.as_str()]) {
        return None;
    }
    let change = |a: u32, b: u32| i64::from(a) - i64::from(b);
    let change = (
        change(after.one, before.one),
        change(after.two, before.two),
        change(after.three, before.three),
    );
    let ones = bought.len() as i64 - 3;
    let star = if change == (ones, 1, 0) {
        2
    } else if change == (ones, -2, 1) {
        3
    } else {
        return None;
    };
    Some((unit_id.clone(), star))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JINX: &str = "DA_Jinx19";
    const LUX: &str = "DA_Lux19";

    fn stars(one: u32, two: u32, three: u32) -> Stars {
        Stars { one, two, three }
    }

    const STILL: [bool; SHOP_SLOTS] = [false; SHOP_SLOTS];

    /// A shop of these champions; "" is an empty slot, "?" an unread card.
    fn shop(cards: [&str; SHOP_SLOTS]) -> [ShopSlot; SHOP_SLOTS] {
        cards.map(|c| match c {
            "" => ShopSlot::Empty,
            "?" => ShopSlot::Card { unit_ids: vec![] },
            id => ShopSlot::Card {
                unit_ids: vec![id.into()],
            },
        })
    }

    impl StarWatch {
        fn still(&mut self, t_ms: u64, cards: [&str; SHOP_SLOTS]) -> Vec<Buy> {
            self.shop(&shop(cards), STILL, t_ms)
        }
    }

    const FULL: [&str; SHOP_SLOTS] = [JINX, LUX, JINX, "DA_Ashe19", "?"];

    /// Reads the same board every 100 ms over `[from, to]`: what it said, once at most.
    fn boards(w: &mut StarWatch, s: Stars, from: u64, to: u64) -> Option<StarUp> {
        let said: Vec<StarUp> = (from..=to)
            .step_by(100)
            .filter_map(|t| w.board(s, t))
            .collect();
        assert!(said.len() <= 1, "{said:?}");
        said.into_iter().next()
    }

    /// A match with a settled board of `s` and a full shop, at 1000.
    fn started(s: Stars) -> StarWatch {
        let mut w = StarWatch::default();
        assert_eq!(boards(&mut w, s, 0, 1000), None);
        assert!(w.still(1000, FULL).is_empty());
        w
    }

    fn sure(said: Option<StarUp>) -> Option<(String, u8)> {
        match said {
            Some(StarUp::Sure { unit_id, star, .. }) => Some((unit_id, star)),
            _ => None,
        }
    }

    fn unclear(said: Option<StarUp>) -> bool {
        matches!(said, Some(StarUp::Unclear { .. }))
    }

    #[test]
    fn the_third_copy_stars_its_champion_up() {
        let mut w = started(stars(6, 2, 0));
        let bought = w.still(1100, ["", LUX, JINX, "DA_Ashe19", "?"]);
        assert_eq!(bought.len(), 1);
        assert_eq!(bought[0].unit_ids, [JINX]);
        // The slot stays empty: bought once.
        assert!(w.still(1150, ["", LUX, JINX, "DA_Ashe19", "?"]).is_empty());
        // The copy lands, then the three merge.
        assert_eq!(boards(&mut w, stars(7, 2, 0), 1200, 1300), None);
        let said = boards(&mut w, stars(4, 3, 0), 1400, 3000);
        assert_eq!(sure(said), Some((JINX.into(), 2)));
    }

    #[test]
    fn two_copies_and_a_third_star_make_sense_too() {
        // One Jinx held and two bought.
        let mut w = started(stars(6, 2, 0));
        w.still(1100, ["", LUX, "", "DA_Ashe19", "?"]);
        let said = boards(&mut w, stars(5, 3, 0), 1200, 3000);
        assert_eq!(sure(said), Some((JINX.into(), 2)));
        // The ninth copy: its 2★ merges with the two before it.
        let mut w = started(stars(6, 3, 0));
        w.still(1100, ["", LUX, JINX, "DA_Ashe19", "?"]);
        let said = boards(&mut w, stars(4, 1, 1), 1200, 3000);
        assert_eq!(sure(said), Some((JINX.into(), 3)));
    }

    #[test]
    fn a_plain_buy_or_none_says_nothing() {
        let mut w = started(stars(6, 2, 0));
        w.still(1100, ["", LUX, JINX, "DA_Ashe19", "?"]);
        assert_eq!(boards(&mut w, stars(7, 2, 0), 1200, 3000), None);
        // A 2★ from an orb, with nothing bought.
        assert_eq!(boards(&mut w, stars(7, 3, 0), 3100, 5000), None);
        // Read as bought but never landed: given up on, not blamed for the next star-up.
        w.still(5000, FULL);
        w.still(5100, ["", LUX, JINX, "DA_Ashe19", "?"]);
        assert_eq!(boards(&mut w, stars(7, 3, 0), 5200, 7000), None);
        assert_eq!(boards(&mut w, stars(5, 4, 0), 7100, 9000), None);
    }

    #[test]
    fn doubt_is_unclear() {
        // Two champions bought at once.
        let mut w = started(stars(6, 2, 0));
        w.still(1100, ["", "", JINX, "DA_Ashe19", "?"]);
        assert!(unclear(boards(&mut w, stars(5, 3, 0), 1200, 3000)));
        // Lux bought while an orb gave the third copy of someone else.
        let mut w = started(stars(6, 2, 0));
        w.still(1100, [JINX, "", JINX, "DA_Ashe19", "?"]);
        assert!(unclear(boards(&mut w, stars(5, 3, 0), 1200, 3000)));
        // A fight between the two boards.
        let mut w = started(stars(6, 2, 0));
        w.still(1100, ["", LUX, JINX, "DA_Ashe19", "?"]);
        assert!(unclear(boards(&mut w, stars(4, 3, 0), 40_000, 42_000)));
        // An Akali card: which of the two isn't known.
        let mut w = started(stars(6, 2, 0));
        let mut akali = shop(FULL);
        akali[0] = ShopSlot::Card {
            unit_ids: vec!["DA_AkaliKDA19".into(), "DA_Akali_TrueDamage19".into()],
        };
        w.shop(&akali, STILL, 1050);
        w.still(1100, ["", LUX, JINX, "DA_Ashe19", "?"]);
        assert!(unclear(boards(&mut w, stars(4, 3, 0), 1200, 3000)));
    }

    #[test]
    fn only_a_card_just_read_can_be_bought() {
        let emptied = ["", LUX, JINX, "DA_Ashe19", "?"];
        // Not read for a while, in a shop that has turned over: the card there was another.
        let mut w = started(stars(6, 2, 0));
        let turned = ["", LUX, "DA_Ashe19", "DA_Ashe19", "?"];
        assert!(w.still(1001 + CARD_FOR_MS, turned).is_empty());
        // The same shop still: it was the card there.
        let mut w = started(stars(6, 2, 0));
        assert_eq!(w.still(1001 + CARD_FOR_MS, emptied).len(), 1);
        let mut w = started(stars(6, 2, 0));
        assert!(w.still(1001 + SAME_SHOP_MS, emptied).is_empty());
        // A reroll whose first card reads empty.
        let mut w = started(stars(6, 2, 0));
        let rerolled = w.shop(&shop(emptied), [true; SHOP_SLOTS], 1100);
        assert!(rerolled.is_empty());
        assert!(w.still(1150, emptied).is_empty());
    }

    #[test]
    fn a_card_in_a_shop_that_stands_still_was_just_read() {
        let mut w = started(stars(6, 2, 0));
        w.still(1100, ["", "", "", "DA_Ashe19", JINX]);
        w.shop_unchanged(3000);
        let last = w.still(3100, ["", "", "", "", JINX]);
        assert_eq!(last.iter().map(|b| b.seen_ms).collect::<Vec<_>>(), [3000]);
        // One that wasn't made out by then may have been another.
        w.still(3200, ["", "", "", "", "?"]);
        w.shop_unchanged(5000);
        assert!(w.still(5100, ["", "", "", "", ""]).is_empty());
    }

    #[test]
    fn a_reroll_that_deals_one_slot_its_champion_again_forgets_the_others() {
        let mut w = started(stars(6, 2, 0));
        let dealt = [JINX, "?", "DA_Ashe19", LUX, LUX];
        w.shop(&shop(dealt), [false, true, true, true, true], 1100);
        assert!(w.still(1200, [JINX, "", "DA_Ashe19", LUX, LUX]).is_empty());
    }
}
