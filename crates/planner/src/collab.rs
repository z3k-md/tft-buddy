//! Which champions have Collab this game: one of the set's [`CollabGroups`], told by what the game
//! shows of it.
//!
//! The trait's own tooltip shows the group whole, and settles it. A shop card, or the panel a
//! right-click opens, tells of one champion. Each group has a penalty for what was seen against it: 1
//! for each time one of its champions was shown without Collab, [`COLLAB_WEIGHT`] for each time
//! another was shown with it. The groups with the least are still possible, and the last one left is
//! the game's, so a misread is outvoted by the reads that follow. A few ordinary shops do: simulated
//! on the set's odds, half the games by the fifth shop and nine in ten by the ninth.
//!
//! A card counts once, however often it's read: until its slot is empty or names another champion, or
//! the shop is rerolled. So does a champion's panel, once a game. Either stands with Collab once it was
//! read with it, as a misread drops the line far more often than it makes one up.
//!
//! The player can pick the group outright, over all of this.

use std::collections::BTreeMap;

use buddy_match::SHOP_SLOTS;
use buddy_set::{Catalog, CollabGroups};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::shop::{ShopFrame, ShopSlot, SlotKind};

/// What a sighting of a champion with Collab outside a group costs that group, against one per
/// sighting of a group's champion without it.
const COLLAB_WEIGHT: u32 = 3;
/// How far ahead of the next group the best one is once it's settled for good: one more misread, at
/// its worst, couldn't put another beside it.
const SETTLED_BY: u32 = COLLAB_WEIGHT + 1;

/// Where the game's Collab group stands, for the planner UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CollabStatus {
    /// The lobby trait's id.
    pub trait_id: String,
    /// Units that have it every game.
    pub always: Vec<String>,
    /// Every group, by index: the picker lists them.
    pub groups: Vec<Vec<String>>,
    /// Groups still possible from what the shop and the panels have shown, by index, in order. All
    /// of them before any evidence.
    pub left: Vec<usize>,
    /// The game's group: the player's pick, else the one the tooltip showed, else the one left.
    pub group: Option<usize>,
    /// The player's pick for this game.
    pub picked: Option<usize>,
    /// The group the trait's tooltip showed, for the log.
    #[serde(skip)]
    pub told: Option<usize>,
    /// Champions the shop or their panel showed with Collab, in catalog order.
    pub seen: Vec<String>,
    /// Champions they showed without it, in catalog order.
    pub ruled_out: Vec<String>,
    /// The evidence against the game's group (or, while none is settled, the groups left): 0
    /// when everything they have shown fits it.
    pub against: u32,
}

/// The arguments of `planner_collab_pick`: pick a group for this game, or (`None`) go back to
/// what the game shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CollabPickArgs {
    pub group: Option<usize>,
}

/// What one game has shown of its Collab group, and the player's pick.
#[derive(Debug, Clone, Default)]
pub(crate) struct Collab {
    /// The champions shown with Collab or without it, by unit id.
    shown: BTreeMap<String, Shown>,
    /// The card in each slot, kept while the slot is hidden, moving or unread.
    cards: [Option<Card>; SHOP_SLOTS],
    /// The group the trait's tooltip showed.
    told: Option<usize>,
    /// The shop and the panels leave no doubt of the group ([`SETTLED_BY`]).
    clear: bool,
    /// The last frame's shop was on screen: a reroll is every card changing in an open shop.
    was_visible: bool,
    /// The player's pick for this game.
    picked: Option<usize>,
}

/// How a champion was shown.
#[derive(Debug, Clone, Default)]
struct Shown {
    /// Cards with Collab.
    with: u32,
    /// Cards without it.
    without: u32,
    /// Whether its panel had it.
    panel: Option<bool>,
}

impl Shown {
    /// How many times with Collab (`has`) or without it.
    fn times(&self, has: bool) -> u32 {
        let cards = if has { self.with } else { self.without };
        cards + u32::from(self.panel == Some(has))
    }
}

/// One card in a slot, and what it has counted for.
#[derive(Debug, Clone)]
struct Card {
    /// The champions it could be. One that several share ("Akali") says nothing, but is a card.
    ids: Vec<String>,
    /// With Collab, without it, or nothing yet.
    counted: Option<bool>,
    /// The trait lines last judged for it.
    judged: Option<Vec<String>>,
}

impl Card {
    /// Whether the slot's card has Collab, when this read of it is the first to say so.
    fn news(&mut self, groups: &CollabGroups, catalog: &Catalog, slot: &ShopSlot) -> Option<bool> {
        let ([id], Some(lines)) = (&self.ids[..], &slot.traits) else {
            return None;
        };
        // A misread name would judge the lines against another champion's traits.
        if !slot.confirmed || !groups.in_any(id) {
            return None;
        }
        if self.counted == Some(true) || self.judged.as_ref() == Some(lines) {
            return None;
        }
        self.judged = Some(lines.clone());
        let has = groups.says(catalog, id, lines)?;
        (self.counted != Some(has)).then_some(has)
    }
}

impl Collab {
    /// Counts what the frame's cards say. Returns whether that's news.
    pub fn note_shop(
        &mut self,
        groups: &CollabGroups,
        catalog: &Catalog,
        frame: &ShopFrame,
    ) -> bool {
        let rerolled = self.was_visible && frame.slots.iter().all(|s| s.changed);
        self.was_visible = frame.visible;
        if !frame.visible {
            return false;
        }
        if rerolled {
            // Every card is new, even one showing the same champion again.
            self.cards = Default::default();
        }
        let mut news = false;
        for (card, slot) in self.cards.iter_mut().zip(&frame.slots) {
            if slot.changed || slot.kind == SlotKind::Unknown {
                continue;
            }
            if slot.kind == SlotKind::Empty {
                *card = None;
                continue;
            }
            let card = match card {
                Some(card) if card.ids == slot.candidate_ids => card,
                other => other.insert(Card {
                    ids: slot.candidate_ids.clone(),
                    counted: None,
                    judged: None,
                }),
            };
            let Some(has) = card.news(groups, catalog, slot) else {
                continue;
            };
            let shown = self.shown.entry(card.ids[0].clone()).or_default();
            if card.counted.replace(has) == Some(false) {
                // Read without Collab before, with it now: its count moves over.
                shown.without -= 1;
            }
            if has {
                shown.with += 1;
            } else {
                shown.without += 1;
            }
            news = true;
        }
        if news {
            self.clear = self.is_clear(groups);
        }
        news
    }

    /// Counts what a unit's panel said. Returns whether that's news.
    pub fn note_panel(&mut self, groups: &CollabGroups, unit_id: &str, has: bool) -> bool {
        let known = self.shown.get(unit_id).and_then(|shown| shown.panel);
        if !groups.in_any(unit_id) || known == Some(true) || known == Some(has) {
            return false;
        }
        self.shown.entry(unit_id.to_owned()).or_default().panel = Some(has);
        self.clear = self.is_clear(groups);
        true
    }

    /// Takes the group the trait's tooltip showed. Returns whether that's news.
    pub fn note_tooltip(&mut self, group: usize) -> bool {
        self.told.replace(group) != Some(group)
    }

    /// Sets the player's pick for this game, or (`None`) drops it.
    pub fn pick(&mut self, group: Option<usize>) {
        self.picked = group;
    }

    /// The game's group is known past doubt: nothing more the shop could say would change it.
    pub fn settled(&self) -> bool {
        self.told.is_some() || self.clear
    }

    fn is_clear(&self, groups: &CollabGroups) -> bool {
        let mut penalties = self.penalties(groups);
        penalties.sort_unstable();
        match penalties[..] {
            [best, next, ..] => next - best >= SETTLED_BY,
            _ => true,
        }
    }

    /// What was seen against each group: see the module docs.
    fn penalties(&self, groups: &CollabGroups) -> Vec<u32> {
        let penalty = |group: &Vec<String>| {
            let against = self.shown.iter().map(|(id, shown)| {
                if group.contains(id) {
                    shown.times(false)
                } else {
                    shown.times(true) * COLLAB_WEIGHT
                }
            });
            against.sum()
        };
        groups.groups.iter().map(penalty).collect()
    }

    pub fn status(&self, groups: &CollabGroups, catalog: &Catalog) -> CollabStatus {
        let penalties = self.penalties(groups);
        let best = penalties.iter().copied().min().unwrap_or(0);
        let left: Vec<usize> = (0..penalties.len())
            .filter(|&g| penalties[g] == best)
            .collect();
        let picked = self.picked.filter(|&g| g < penalties.len());
        let only = (left.len() == 1).then(|| left[0]);
        let group = picked.or(self.told).or(only);
        let in_catalog_order = |has: bool| -> Vec<String> {
            let ids = catalog.units.iter().map(|u| &u.id);
            let shown = |id: &&String| self.shown.get(*id).is_some_and(|s| s.times(has) > 0);
            ids.filter(shown).cloned().collect()
        };
        CollabStatus {
            trait_id: groups.trait_id.clone(),
            always: groups.always.clone(),
            groups: groups.groups.clone(),
            group,
            against: group.map_or(best, |g| penalties[g]),
            left,
            picked,
            told: self.told,
            seen: in_catalog_order(true),
            ruled_out: in_catalog_order(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::slice::from_ref;

    use super::*;
    use crate::testing::{bought, card, shop};

    const KATARINA: &str = "DA_Katarina19";
    const NASUS: &str = "DA_Nasus19";

    /// A game of Set 19, and what its shops and panels have shown.
    #[derive(Clone)]
    struct Game {
        catalog: Catalog,
        groups: CollabGroups,
        collab: Collab,
    }

    impl Game {
        fn new() -> Game {
            let pack = include_str!("../tests/fixtures/setpack.set19.json");
            let catalog = Catalog::from_setpack(&serde_json::from_str(pack).unwrap());
            Game {
                groups: CollabGroups::for_catalog(&catalog).unwrap(),
                catalog,
                collab: Collab::default(),
            }
        }

        /// A card of a champion whose own traits all read, and Collab if it `has` it.
        fn card(&self, id: &str, has: bool) -> ShopSlot {
            let traits = &self.catalog.unit(id).unwrap().traits;
            let own = traits.iter().filter(|t| **t != self.groups.trait_id);
            let names = own.map(|t| self.catalog.trait_(t).unwrap().name.clone());
            let collab = has.then(|| "Collab".to_owned());
            ShopSlot {
                traits: Some(names.chain(collab).collect()),
                confirmed: true,
                ..card(&[id])
            }
        }

        fn frame(&mut self, frame: &ShopFrame) -> bool {
            self.collab.note_shop(&self.groups, &self.catalog, frame)
        }

        /// A read of these cards, the rest of the shop bought: whether it was news.
        fn read(&mut self, cards: &[ShopSlot]) -> bool {
            let slot = |i| cards.get(i).cloned().unwrap_or_else(bought);
            self.frame(&shop(0, std::array::from_fn(slot)))
        }

        fn panel(&mut self, id: &str, has: bool) -> bool {
            self.collab.note_panel(&self.groups, id, has)
        }

        fn status(&self) -> CollabStatus {
            self.collab.status(&self.groups, &self.catalog)
        }

        /// How many times the only champion shown was with Collab, and without it: what's against a
        /// group of others, and against one of its own.
        fn times(&self, id: &str) -> (u32, u32) {
            let against = |its_own: bool| {
                let mut groups = self.groups.groups.iter();
                let group = groups.position(|g| g.iter().any(|unit| unit == id) == its_own);
                let mut picked = self.clone();
                picked.collab.pick(group);
                picked.status().against
            };
            (against(false) / COLLAB_WEIGHT, against(true))
        }
    }

    /// A card as the reader gave it, its lines split by " / ".
    fn as_read(id: &str, lines: &str) -> ShopSlot {
        ShopSlot {
            traits: Some(lines.split(" / ").map(str::to_owned).collect()),
            confirmed: true,
            ..card(&[id])
        }
    }

    /// The last recorded game's shops (group 2: Gnar, Camille, Nasus, Yuumi, Shyvana), as read.
    #[test]
    fn the_recorded_games_shops_settle_on_its_group() {
        let mut game = Game::new();
        game.read(&[
            as_read("DA_Zoe19", "& Arcanist"),
            as_read("DA_Kayn19", "Heartstee / Slayer,"),
            as_read("DA_Olaf19", "Pentakill / Rock / Juggernau"),
        ]);
        game.read(&[
            as_read(KATARINA, "Classical / Slayer"),
            as_read("DA_Varus19", "Rock / Encore"),
            as_read("DA_Qiyana19", "TruSam gers / Renegade"),
        ]);
        game.read(&[
            as_read(NASUS, "Classical / Bodyguar* / Q Collab"),
            as_read("DA_Galio19", "Jazz / Frontman"),
        ]);
        game.read(&[
            as_read("DA_Camille19", "Rock / Slayer / Q Collab"),
            as_read("DA_Amumu19", "Emo"),
            as_read("DA_Braum19", "Illbeats / Juggernaut"),
        ]);
        let status = game.status();
        assert_eq!((status.group, &status.left[..]), (Some(1), &[1][..]));
        assert_eq!(status.seen, ["DA_Camille19", NASUS]);
        assert!(status.ruled_out.contains(&KATARINA.to_owned()));
    }

    #[test]
    fn a_card_counts_once_however_often_it_is_read() {
        let mut game = Game::new();
        let katarina = game.card(KATARINA, false);
        assert!(game.read(from_ref(&katarina)));
        for _ in 0..4 {
            assert!(!game.read(from_ref(&katarina)));
        }
        assert_eq!(game.times(KATARINA), (0, 1));
    }

    #[test]
    fn a_card_hidden_moving_unread_or_of_a_champion_in_no_group_says_nothing() {
        let mut game = Game::new();
        let lillia = game.card("DA_Lillia19", false);
        let moving = ShopSlot {
            changed: true,
            ..lillia.clone()
        };
        let unread = ShopSlot {
            traits: None,
            ..lillia.clone()
        };
        let unconfirmed = ShopSlot {
            confirmed: false,
            ..lillia.clone()
        };
        let (sona, jax) = (game.card("DA_Sona19", true), game.card("DA_Jax19", false));
        assert!(!game.read(&[moving, unread, unconfirmed, sona, jax]));
        let mut hidden = shop(0, std::array::from_fn(|_| lillia.clone()));
        hidden.visible = false;
        assert!(!game.frame(&hidden));
        assert!(game.read(&[lillia]), "or else it does");
    }

    /// Katarina, bought, Sona, then Katarina again is two Katarina cards, even when what came between
    /// says nothing itself.
    #[test]
    fn a_slots_card_ends_when_it_shows_anything_else() {
        let game = Game::new();
        let katarina = [game.card(KATARINA, false)];
        let akali = card(&["DA_AkaliKDA19", "DA_Akali_TrueDamage19"]);
        for between in [
            bought(),
            game.card("DA_Sona19", true),
            card(&["DA_Jax19"]),
            akali,
        ] {
            let mut game = game.clone();
            game.read(&katarina);
            game.read(&[between]);
            assert!(game.read(&katarina));
            assert_eq!(game.times(KATARINA), (0, 2));
        }
    }

    #[test]
    fn a_slot_hidden_moving_or_unread_keeps_its_card_until_a_reroll() {
        let mut game = Game::new();
        let katarina = [game.card(KATARINA, false)];
        let mut hidden = shop(0, std::array::from_fn(|_| katarina[0].clone()));
        hidden.visible = false;
        let moving = ShopSlot {
            changed: true,
            ..card(&["DA_Vi19"])
        };
        game.read(&katarina);
        game.frame(&hidden);
        game.read(from_ref(&moving));
        game.read(&[card(&[])]);
        assert!(!game.read(&katarina), "the same card");

        // A reroll that offers her in the same slot again.
        game.frame(&shop(0, std::array::from_fn(|_| moving.clone())));
        assert!(game.read(&katarina));
        assert_eq!(game.times(KATARINA), (0, 2));
    }

    #[test]
    fn a_card_read_with_collab_keeps_it() {
        let mut game = Game::new();
        let (with, without) = (game.card(NASUS, true), game.card(NASUS, false));
        // Read with Collab, then the line dropped: still Collab, counted once.
        game.read(from_ref(&with));
        game.read(from_ref(&without));
        game.read(from_ref(&with));
        assert_eq!(game.times(NASUS), (1, 0));
        // Another slot read without it first, then with it: the count moves over.
        game.read(&[bought(), without]);
        assert_eq!(game.times(NASUS), (1, 1));
        game.read(&[bought(), with]);
        assert_eq!(game.times(NASUS), (2, 0));
    }

    /// One card's say settles nothing for good, however few groups it leaves; the tooltip does.
    #[test]
    fn the_group_is_settled_once_no_misread_could_change_it() {
        let mut game = Game::new();
        assert!(!game.collab.settled());
        let members = game.groups.groups[1].clone();
        let mut settled_after = None;
        for (n, id) in members.iter().enumerate() {
            assert!(game.panel(id, true));
            if !game.collab.settled() {
                continue;
            }
            settled_after.get_or_insert(n + 1);
            for other in game.groups.everyone() {
                let mut wrong = game.clone();
                let has = !members.iter().any(|id| id == other);
                wrong.read(&[game.card(other, has)]);
                assert_eq!(wrong.status().group, Some(1), "{other}");
            }
        }
        assert!(settled_after.is_some_and(|n| n > 1), "{settled_after:?}");
        let mut told = Collab::default();
        assert!(told.note_tooltip(1) && told.settled());
    }

    #[test]
    fn a_misread_that_rules_out_the_true_group_is_outvoted() {
        let mut game = Game::new();
        // Group 2's Gnar misread once as not Collab, then the shop shows the group plainly.
        game.read(&[game.card("DA_Gnar19", false)]);
        for id in [NASUS, "DA_Camille19", "DA_Yuumi19"] {
            game.read(&[bought(), game.card(id, true)]);
        }
        let s = game.status();
        assert_eq!(s.group, Some(1));
        assert_eq!(s.against, 1, "the misread still stands against it");
    }

    #[test]
    fn the_tooltip_settles_the_group_over_what_the_shop_says() {
        let mut game = Game::new();
        // Group 2's Nasus misread without Collab.
        game.read(&[game.card(NASUS, false)]);
        assert!(game.collab.note_tooltip(1));
        assert!(!game.collab.note_tooltip(1), "seen again");
        let s = game.status();
        assert_eq!((s.group, s.told, s.against), (Some(1), Some(1), 1));
        game.collab.pick(Some(7));
        assert_eq!(game.status().group, Some(7), "the player's word");
    }

    #[test]
    fn a_panel_counts_once_a_game_and_keeps_collab_once_read_with_it() {
        let mut game = Game::new();
        assert!(game.panel(NASUS, false));
        assert!(!game.panel(NASUS, false));
        assert!(game.panel(NASUS, true), "its last line was missed before");
        assert!(!game.panel(NASUS, false));
        assert!(!game.panel("DA_Sona19", true), "she always has it");
        assert!(!game.panel("DA_Jax19", false), "in no group");
        assert!(game.panel(KATARINA, false));
        let s = game.status();
        assert_eq!(s.seen, [NASUS]);
        assert_eq!(s.ruled_out, [KATARINA]);
        let has_nasus = |&at: &usize| game.groups.groups[at].contains(&s.seen[0]);
        assert!(s.left.iter().all(has_nasus));
    }

    #[test]
    fn the_players_pick_wins() {
        let mut game = Game::new();
        let fresh = game.status();
        assert_eq!((fresh.left.len(), fresh.group), (40, None));
        game.read(&[game.card(NASUS, true)]);
        game.collab.pick(Some(7));
        let s = game.status();
        assert_eq!((s.group, s.picked), (Some(7), Some(7)));
        assert!(
            !s.left.contains(&7),
            "the shop says otherwise, the pick still wins"
        );
        game.collab.pick(Some(99));
        assert_eq!(game.status().picked, None, "no such group");
    }
}
