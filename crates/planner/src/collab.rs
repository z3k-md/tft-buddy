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
    use super::*;
    use crate::shop::NormRect;

    fn set19() -> Catalog {
        let pack = include_str!("../tests/fixtures/setpack.set19.json");
        Catalog::from_setpack(&serde_json::from_str(pack).unwrap())
    }

    fn lines(s: &str) -> Vec<String> {
        s.split(" / ").map(str::to_owned).collect()
    }

    fn slot(id: &str, traits: Option<&str>) -> ShopSlot {
        ShopSlot {
            kind: SlotKind::Resolved,
            candidate_ids: vec![id.to_owned()],
            changed: false,
            rect: NormRect {
                x: 0.3,
                y: 0.85,
                w: 0.07,
                h: 0.14,
            },
            traits: traits.map(lines),
            confirmed: true,
        }
    }

    fn empty() -> ShopSlot {
        ShopSlot {
            kind: SlotKind::Empty,
            candidate_ids: vec![],
            traits: None,
            ..slot("x", None)
        }
    }

    fn shop(slots: Vec<ShopSlot>) -> ShopFrame {
        let mut slots = slots.into_iter();
        ShopFrame {
            epoch: 1,
            seq: 0,
            t_ms: 0,
            visible: true,
            slots: std::array::from_fn(|_| slots.next().unwrap_or_else(empty)),
        }
    }

    /// How many times a champion was shown with Collab, and without it.
    fn times(collab: &Collab, id: &str) -> (u32, u32) {
        let shown = collab.shown.get(id);
        shown.map_or((0, 0), |s| (s.times(true), s.times(false)))
    }

    /// The last recorded game's shops (group 2: Gnar, Camille, Nasus, Yuumi, Shyvana), as read.
    #[test]
    fn the_recorded_games_shops_settle_on_its_group() {
        let c = set19();
        let g = CollabGroups::for_catalog(&c).unwrap();
        let mut collab = Collab::default();
        let shops = [
            vec![
                slot("DA_Zoe19", Some("& Arcanist")),
                slot("DA_Kayn19", Some("Heartstee / Slayer,")),
                slot("DA_Olaf19", Some("Pentakill / Rock / Juggernau")),
            ],
            vec![
                slot("DA_Katarina19", Some("Classical / Slayer")),
                slot("DA_Varus19", Some("Rock / Encore")),
                slot("DA_Qiyana19", Some("TruSam gers / Renegade")),
            ],
            vec![
                slot("DA_Nasus19", Some("Classical / Bodyguar* / Q Collab")),
                slot("DA_Galio19", Some("Jazz / Frontman")),
            ],
            vec![
                slot("DA_Camille19", Some("Rock / Slayer / Q Collab")),
                slot("DA_Amumu19", Some("Emo")),
                slot("DA_Braum19", Some("Illbeats / Juggernaut")),
            ],
        ];
        for (n, s) in shops.into_iter().enumerate() {
            collab.note_shop(&g, &c, &shop(s));
            let status = collab.status(&g, &c);
            if n == 3 {
                assert_eq!(status.group, Some(1), "{status:?}");
                assert_eq!(status.left, [1]);
            }
        }
        let status = collab.status(&g, &c);
        assert_eq!(status.seen, ["DA_Camille19", "DA_Nasus19"]);
        assert!(status.ruled_out.contains(&"DA_Katarina19".to_owned()));
    }

    #[test]
    fn a_card_counts_once_and_unread_moving_or_hidden_cards_not_at_all() {
        let c = set19();
        let g = CollabGroups::for_catalog(&c).unwrap();
        let mut collab = Collab::default();
        let kat = || slot("DA_Katarina19", Some("Classical / Slayer"));
        for _ in 0..5 {
            collab.note_shop(&g, &c, &shop(vec![kat()]));
        }
        assert_eq!(times(&collab, "DA_Katarina19"), (0, 1));
        // Another champion in the slot, then Katarina again: a new card.
        collab.note_shop(
            &g,
            &c,
            &shop(vec![slot("DA_Varus19", Some("Rock / Encore"))]),
        );
        collab.note_shop(&g, &c, &shop(vec![kat()]));
        assert_eq!(times(&collab, "DA_Katarina19"), (0, 2));

        let mut moving = slot("DA_Lillia19", Some("KIDA / Bodyguar"));
        moving.changed = true;
        let unread = slot("DA_Lillia19", None);
        let sona = slot("DA_Sona19", Some("Producer / Q Collab"));
        let outside = slot("DA_Jax19", Some("EDM / Bodyguard / Swiftstriker"));
        let mut hidden = shop(vec![slot("DA_Lillia19", Some("KIDA / Bodyguar"))]);
        hidden.visible = false;
        let mut unconfirmed = slot("DA_Lillia19", Some("KIDA / Bodyguar"));
        unconfirmed.confirmed = false;
        assert!(!collab.note_shop(&g, &c, &shop(vec![empty(), moving, unread, sona, outside])));
        assert!(!collab.note_shop(&g, &c, &hidden));
        assert!(!collab.note_shop(&g, &c, &shop(vec![unconfirmed])));
        assert_eq!(times(&collab, "DA_Lillia19"), (0, 0));
    }

    /// A slot's card ends when the slot shows something else, even something that says nothing:
    /// Katarina, bought, Sona, then Katarina again is two Katarina cards.
    #[test]
    fn a_slots_card_ends_when_it_shows_anything_else() {
        let c = set19();
        let g = CollabGroups::for_catalog(&c).unwrap();
        let kat = || slot("DA_Katarina19", Some("Classical / Slayer"));
        for between in [
            vec![empty()],
            vec![slot("DA_Sona19", Some("Producer / Q Collab"))],
            vec![slot("DA_Jax19", None)],
            vec![ShopSlot {
                kind: SlotKind::Ambiguous,
                candidate_ids: vec!["DA_AkaliKDA19".into(), "DA_Akali_TrueDamage19".into()],
                ..slot("x", None)
            }],
        ] {
            let mut collab = Collab::default();
            assert!(collab.note_shop(&g, &c, &shop(vec![kat()])));
            collab.note_shop(&g, &c, &shop(between.clone()));
            assert!(collab.note_shop(&g, &c, &shop(vec![kat()])), "{between:?}");
            assert_eq!(times(&collab, "DA_Katarina19"), (0, 2));
        }
        // Hidden, moving or unread between: the same card.
        let mut collab = Collab::default();
        collab.note_shop(&g, &c, &shop(vec![kat()]));
        let mut hidden = shop(vec![kat()]);
        hidden.visible = false;
        collab.note_shop(&g, &c, &hidden);
        let mut moving = slot("DA_Vi19", None);
        moving.changed = true;
        collab.note_shop(&g, &c, &shop(vec![moving]));
        collab.note_shop(
            &g,
            &c,
            &shop(vec![ShopSlot {
                kind: SlotKind::Unknown,
                candidate_ids: vec![],
                ..slot("x", None)
            }]),
        );
        assert!(!collab.note_shop(&g, &c, &shop(vec![kat()])));
        assert_eq!(times(&collab, "DA_Katarina19"), (0, 1));
        // A reroll that offers Katarina in the same slot again: a new card.
        let mut rerolled = shop(vec![kat()]);
        rerolled.slots.iter_mut().for_each(|s| s.changed = true);
        collab.note_shop(&g, &c, &rerolled);
        assert!(collab.note_shop(&g, &c, &shop(vec![kat()])));
        assert_eq!(times(&collab, "DA_Katarina19"), (0, 2));
    }

    #[test]
    fn a_card_read_with_collab_keeps_it() {
        let c = set19();
        let g = CollabGroups::for_catalog(&c).unwrap();
        let mut collab = Collab::default();
        let with = || slot("DA_Nasus19", Some("Classical / Bodyguard / Collab"));
        let without = || slot("DA_Nasus19", Some("Classical / Bodyguard"));
        // Read with Collab, then the line dropped: still Collab, counted once.
        collab.note_shop(&g, &c, &shop(vec![with()]));
        collab.note_shop(&g, &c, &shop(vec![without()]));
        collab.note_shop(&g, &c, &shop(vec![with()]));
        assert_eq!(times(&collab, "DA_Nasus19"), (1, 0));
        // Another slot read without it first, then with it: the count moves over.
        collab.note_shop(&g, &c, &shop(vec![empty(), without()]));
        collab.note_shop(&g, &c, &shop(vec![empty(), with()]));
        assert_eq!(times(&collab, "DA_Nasus19"), (2, 0));
        assert_eq!(collab.status(&g, &c).against, 0);
    }

    /// One card's say settles nothing for good, however few groups it leaves; the tooltip does.
    #[test]
    fn the_group_is_settled_once_no_misread_could_change_it() {
        let c = set19();
        let g = CollabGroups::for_catalog(&c).unwrap();
        let mut collab = Collab::default();
        assert!(!collab.settled());
        let members = &g.groups[1];
        let mut settled_after = None;
        for (n, id) in members.iter().enumerate() {
            assert!(collab.note_panel(&g, id, true));
            if collab.settled() {
                settled_after.get_or_insert(n + 1);
                for other in g.everyone() {
                    let mut wrong = collab.clone();
                    let misread = wrong.shown.entry(other.to_owned()).or_default();
                    if members.iter().any(|id| id == other) {
                        misread.without += 1;
                    } else {
                        misread.with += 1;
                    }
                    assert_eq!(wrong.status(&g, &c).group, Some(1));
                }
            }
        }
        assert!(settled_after.is_some_and(|n| n > 1), "{settled_after:?}");
        let mut told = Collab::default();
        assert!(told.note_tooltip(1) && told.settled());
    }

    #[test]
    fn a_misread_that_rules_out_the_true_group_is_outvoted() {
        let c = set19();
        let g = CollabGroups::for_catalog(&c).unwrap();
        let mut collab = Collab::default();
        // Group 2's Gnar misread once as not Collab, then the shop shows the group plainly.
        let wrong = shop(vec![slot("DA_Gnar19", Some("Pentakill / Trickshot"))]);
        collab.note_shop(&g, &c, &wrong);
        for s in [
            slot("DA_Nasus19", Some("Classical / Bodyguard / Collab")),
            slot("DA_Camille19", Some("Rock / Slayer / Collab")),
            slot("DA_Yuumi19", Some("Illbeats / Encore / Collab")),
        ] {
            collab.note_shop(&g, &c, &shop(vec![empty(), s]));
        }
        let s = collab.status(&g, &c);
        assert_eq!(s.group, Some(1));
        assert_eq!(s.against, 1, "the misread still stands against it");
    }

    #[test]
    fn the_tooltip_settles_the_group_over_what_the_shop_says() {
        let c = set19();
        let g = CollabGroups::for_catalog(&c).unwrap();
        let mut collab = Collab::default();
        // Group 1's Nasus misread without Collab.
        let wrong = shop(vec![slot("DA_Nasus19", Some("Classical / Bodyguard"))]);
        collab.note_shop(&g, &c, &wrong);
        assert!(collab.note_tooltip(1));
        assert!(!collab.note_tooltip(1), "seen again");
        let s = collab.status(&g, &c);
        assert_eq!((s.group, s.told, s.against), (Some(1), Some(1), 1));
        collab.pick(Some(7));
        assert_eq!(collab.status(&g, &c).group, Some(7), "the player's word");
    }

    #[test]
    fn a_panel_counts_once_a_game_and_keeps_collab_once_read_with_it() {
        let c = set19();
        let g = CollabGroups::for_catalog(&c).unwrap();
        let mut collab = Collab::default();
        let mut note = |id: &str, has| collab.note_panel(&g, id, has);
        assert!(note("DA_Nasus19", false));
        assert!(!note("DA_Nasus19", false));
        assert!(note("DA_Nasus19", true), "its last line was missed before");
        assert!(!note("DA_Nasus19", false));
        assert!(!note("DA_Sona19", true), "she always has it");
        assert!(!note("DA_Jax19", false), "in no group");
        assert!(note("DA_Katarina19", false));
        let s = collab.status(&g, &c);
        assert_eq!(s.seen, ["DA_Nasus19"]);
        assert_eq!(s.ruled_out, ["DA_Katarina19"]);
        assert!(s.left.iter().all(|&i| g.groups[i].contains(&s.seen[0])));
    }

    #[test]
    fn the_players_pick_wins() {
        let c = set19();
        let g = CollabGroups::for_catalog(&c).unwrap();
        let mut collab = Collab::default();
        let fresh = collab.status(&g, &c);
        assert_eq!(fresh.left.len(), 40);
        assert_eq!(fresh.group, None);
        collab.note_shop(
            &g,
            &c,
            &shop(vec![slot(
                "DA_Nasus19",
                Some("Classical / Bodyguard / Collab"),
            )]),
        );
        collab.pick(Some(7));
        let s = collab.status(&g, &c);
        assert_eq!((s.group, s.picked), (Some(7), Some(7)));
        assert!(
            !s.left.contains(&7),
            "the shop says otherwise, the pick still wins"
        );
        collab.pick(Some(99));
        assert_eq!(collab.status(&g, &c).picked, None, "no such group");
    }
}
