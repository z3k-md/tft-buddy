//! Which champion a buy starred up, from two reads that must agree: the shop saw exactly one
//! champion bought, and the board's star counts then changed exactly as that star-up changes
//! them. Neither read is enough alone: the board counts stars but doesn't know whose they are,
//! and the shop knows who was bought but not how many copies the player held.
//!
//! No mark the player sees uses it. The game-state reader names units by it (`buddy_gamestate`'s
//! `units`), and dev builds log what it says beside the champions the player ticks off by hand
//! (`src-tauri/src/dev/star_log.rs`), to learn whether it could ever be trusted to tick them off
//! itself. So it says nothing unless sure: a change with two champions bought in
//! it, a unit sold or a gap in the reads is [`StarUp::Unclear`].
//!
//! The arithmetic: three copies make the next star. Buying `k` copies of one champion that make
//! its 2★ takes `3 - k` 1★ units off the board and bench and adds one 2★. When that 2★ is the
//! third, all three merge again: two 2★ fewer and one 3★ more.

use serde::{Deserialize, Serialize};

use crate::shop::{MIN_CONFIDENCE, SHOP_SLOTS, ShopFrame, SlotKind};

/// How long before a slot reads empty its champion may last have been read, for the emptying to
/// be a buy: the shop is read many times a second, so a longer gap hid something.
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
                _ => stars.three += 1,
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
    /// Per slot, the champions last read there and when.
    cards: [Option<(Vec<String>, u64)>; SHOP_SLOTS],
    /// Buys the board hasn't answered for yet.
    buys: Vec<Buy>,
    /// The last settled board with no buy waiting on it, and when it was last seen.
    before: Option<(Stars, u64)>,
    run: Option<Run>,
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
    pub fn new() -> StarWatch {
        StarWatch::default()
    }

    /// Takes a shop read, and returns the cards bought since the last one.
    pub fn shop(&mut self, frame: &ShopFrame) -> Vec<Buy> {
        if !frame.visible {
            return Vec::new();
        }
        if frame.slots.iter().all(|s| s.changed) {
            // A reroll: nothing left of the last shop was bought.
            self.cards = Default::default();
        }
        let card_for = if self.same_shop(frame) {
            SAME_SHOP_MS
        } else {
            CARD_FOR_MS
        };
        let mut bought = Vec::new();
        for (card, slot) in self.cards.iter_mut().zip(&frame.slots) {
            if slot.confidence < MIN_CONFIDENCE {
                continue;
            }
            match slot.kind {
                SlotKind::Resolved | SlotKind::Ambiguous => {
                    *card = Some((slot.candidate_ids.clone(), frame.t_ms));
                }
                SlotKind::Empty if !slot.changed => {
                    if let Some((unit_ids, at)) = card.take()
                        && frame.t_ms.saturating_sub(at) <= card_for
                    {
                        bought.push(Buy {
                            unit_ids,
                            seen_ms: at,
                            t_ms: frame.t_ms,
                        });
                    }
                }
                SlotKind::Empty | SlotKind::Unknown => {}
            }
        }
        self.buys.extend(bought.iter().cloned());
        bought
    }

    /// Whether the cards in sight are the ones last read there: at least two of them, and none
    /// another.
    fn same_shop(&self, frame: &ShopFrame) -> bool {
        let slots = self.cards.iter().zip(&frame.slots);
        let mut seen = slots.filter(|(_, s)| s.named()).map(|(card, slot)| {
            card.as_ref()
                .is_some_and(|(ids, _)| *ids == slot.candidate_ids)
        });
        let count = seen.clone().count();
        count >= 2 && seen.all(|same| same)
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
    use crate::shop::{NormRect, ShopSlot};

    const JINX: &str = "DA_Jinx19";
    const LUX: &str = "DA_Lux19";

    fn stars(one: u32, two: u32, three: u32) -> Stars {
        Stars { one, two, three }
    }

    /// A shop of these champions; "" is an empty slot, "?" an unread card.
    fn shop(t_ms: u64, cards: [&str; SHOP_SLOTS]) -> ShopFrame {
        ShopFrame {
            epoch: 1,
            seq: 0,
            t_ms,
            visible: true,
            slots: cards.map(|c| ShopSlot {
                kind: match c {
                    "" => SlotKind::Empty,
                    "?" => SlotKind::Unknown,
                    _ => SlotKind::Resolved,
                },
                candidate_ids: match c {
                    "" | "?" => vec![],
                    id => vec![id.into()],
                },
                confidence: if c == "?" { 0.0 } else { 1.0 },
                changed: false,
                rect: NormRect {
                    x: 0.0,
                    y: 0.0,
                    w: 0.1,
                    h: 0.1,
                },
                traits: None,
                confirmed: false,
            }),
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
        let mut w = StarWatch::new();
        assert_eq!(boards(&mut w, s, 0, 1000), None);
        assert!(w.shop(&shop(1000, FULL)).is_empty());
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
        let bought = w.shop(&shop(1100, ["", LUX, JINX, "DA_Ashe19", "?"]));
        assert_eq!(bought.len(), 1);
        assert_eq!(bought[0].unit_ids, [JINX]);
        // The slot stays empty: bought once.
        assert!(
            w.shop(&shop(1150, ["", LUX, JINX, "DA_Ashe19", "?"]))
                .is_empty()
        );
        // The copy lands, then the three merge.
        assert_eq!(boards(&mut w, stars(7, 2, 0), 1200, 1300), None);
        let said = boards(&mut w, stars(4, 3, 0), 1400, 3000);
        assert_eq!(sure(said), Some((JINX.into(), 2)));
    }

    #[test]
    fn two_copies_and_a_third_star_make_sense_too() {
        // One Jinx held and two bought.
        let mut w = started(stars(6, 2, 0));
        w.shop(&shop(1100, ["", LUX, "", "DA_Ashe19", "?"]));
        let said = boards(&mut w, stars(5, 3, 0), 1200, 3000);
        assert_eq!(sure(said), Some((JINX.into(), 2)));
        // The ninth copy: its 2★ merges with the two before it.
        let mut w = started(stars(6, 3, 0));
        w.shop(&shop(1100, ["", LUX, JINX, "DA_Ashe19", "?"]));
        let said = boards(&mut w, stars(4, 1, 1), 1200, 3000);
        assert_eq!(sure(said), Some((JINX.into(), 3)));
    }

    #[test]
    fn a_plain_buy_or_none_says_nothing() {
        let mut w = started(stars(6, 2, 0));
        w.shop(&shop(1100, ["", LUX, JINX, "DA_Ashe19", "?"]));
        assert_eq!(boards(&mut w, stars(7, 2, 0), 1200, 3000), None);
        // A 2★ from an orb, with nothing bought.
        assert_eq!(boards(&mut w, stars(7, 3, 0), 3100, 5000), None);
        // Read as bought but never landed: given up on, not blamed for the next star-up.
        w.shop(&shop(5000, FULL));
        w.shop(&shop(5100, ["", LUX, JINX, "DA_Ashe19", "?"]));
        assert_eq!(boards(&mut w, stars(7, 3, 0), 5200, 7000), None);
        assert_eq!(boards(&mut w, stars(5, 4, 0), 7100, 9000), None);
    }

    #[test]
    fn doubt_is_unclear() {
        // Two champions bought at once.
        let mut w = started(stars(6, 2, 0));
        w.shop(&shop(1100, ["", "", JINX, "DA_Ashe19", "?"]));
        assert!(unclear(boards(&mut w, stars(5, 3, 0), 1200, 3000)));
        // Lux bought while an orb gave the third copy of someone else.
        let mut w = started(stars(6, 2, 0));
        w.shop(&shop(1100, [JINX, "", JINX, "DA_Ashe19", "?"]));
        assert!(unclear(boards(&mut w, stars(5, 3, 0), 1200, 3000)));
        // A fight between the two boards.
        let mut w = started(stars(6, 2, 0));
        w.shop(&shop(1100, ["", LUX, JINX, "DA_Ashe19", "?"]));
        assert!(unclear(boards(&mut w, stars(4, 3, 0), 40_000, 42_000)));
        // An Akali card: which of the two isn't known.
        let mut w = started(stars(6, 2, 0));
        let mut akali = shop(1050, FULL);
        akali.slots[0].kind = SlotKind::Ambiguous;
        akali.slots[0].candidate_ids = vec!["DA_AkaliKDA19".into(), "DA_Akali_TrueDamage19".into()];
        w.shop(&akali);
        w.shop(&shop(1100, ["", LUX, JINX, "DA_Ashe19", "?"]));
        assert!(unclear(boards(&mut w, stars(4, 3, 0), 1200, 3000)));
    }

    #[test]
    fn only_a_card_just_read_can_be_bought() {
        let emptied = ["", LUX, JINX, "DA_Ashe19", "?"];
        // Not read for a while, in a shop that has turned over: the card there was another.
        let mut w = started(stars(6, 2, 0));
        let turned = ["", LUX, "DA_Ashe19", "DA_Ashe19", "?"];
        assert!(w.shop(&shop(1001 + CARD_FOR_MS, turned)).is_empty());
        // The same shop still: it was the card there.
        let mut w = started(stars(6, 2, 0));
        assert_eq!(w.shop(&shop(1001 + CARD_FOR_MS, emptied)).len(), 1);
        let mut w = started(stars(6, 2, 0));
        assert!(w.shop(&shop(1001 + SAME_SHOP_MS, emptied)).is_empty());
        // A reroll whose first card reads empty.
        let mut w = started(stars(6, 2, 0));
        let mut rerolled = shop(1100, emptied);
        rerolled.slots.iter_mut().for_each(|s| s.changed = true);
        assert!(w.shop(&rerolled).is_empty());
        assert!(w.shop(&shop(1150, emptied)).is_empty());
        // A hidden shop says nothing.
        let mut w = started(stars(6, 2, 0));
        let mut hidden = shop(1100, emptied);
        hidden.visible = false;
        assert!(w.shop(&hidden).is_empty());
    }
}
