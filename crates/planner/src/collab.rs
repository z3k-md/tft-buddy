//! Which champions have Collab this game.
//!
//! Set 19's Collab is a lobby trait: each game picks one of 40 fixed groups of five or six
//! champions and gives them Collab, and Sona always has it. The groups are known
//! (`data/collab.json`, [`CollabGroups`]); which one this game uses is not, until the game shows
//! it: all at once in the trait's own tooltip, or a champion at a time in the shop and in the panel
//! a right-click opens.
//!
//! # The tooltip
//!
//! It has the portrait of everyone with Collab this game, which is one group and no other
//! ([`CollabGroups::shown_by`]). So it settles the group at once, whatever the shop has said.
//!
//! # What the shop says
//!
//! A shop card lists its champion's traits above the name, and Collab is one of them when the
//! champion has it this game. [`card_says`] reads a card's trait lines (the shop reader's OCR):
//!
//! - a line that reads as Collab says the champion **is** Collab;
//! - every one of the champion's own traits read, and no other line that could be a mangled
//!   Collab, says it **isn't**;
//! - anything less (a line missed, one too garbled to place) says nothing.
//!
//! Both answers count. A champion shown with Collab keeps only the groups holding it; one shown
//! without rules out every group holding it, so a few ordinary shops settle the game's group
//! (simulated on the set's shop odds: half the games by the fifth shop, nine in ten by the
//! ninth).
//!
//! A champion's panel lists its traits the same way, and says the same of its champion: one
//! sighting a game, which stands with Collab once it was read with it.
//!
//! # Settling on a group
//!
//! Each card counts once: a still card read again, or brought back after a carousel, adds
//! nothing. A slot's card lasts until the slot settles empty, reads confidently as another
//! champion, or the shop is rerolled, whether or not that next card says anything; so a
//! champion bought and offered again later in the same slot is a new card. Only a name the
//! reader confirmed counts (`ShopSlot::confirmed`): a cached misread would judge the lines
//! against the wrong champion's traits. A card read with Collab keeps it: a later read of the
//! same card that drops the line doesn't count against, and one read without it first and with
//! it after moves its count over. Each group scores a penalty for the evidence against it:
//! one per sighting of one of its champions without Collab, three per sighting of a champion
//! outside it with Collab (a misread rarely invents "Collab"; it can drop the line). The groups
//! with the lowest penalty are still possible; once one is left, it is the game's group. A
//! misread that rules out the true group is outvoted by the reads that follow; until it is, the
//! status says how many reads stand against the group it settled on.
//!
//! # The player's word
//!
//! The player can pick the group outright, over what the game has shown. The host keeps all of
//! it per game and clears it when the next one starts.

use std::collections::{BTreeMap, BTreeSet};

use crate::names::name_key;
use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::shop::{MIN_CONFIDENCE, SHOP_SLOTS, ShopFrame, SlotKind};

/// The bundled groups' text, compiled in.
const BUNDLED_JSON: &str = include_str!("../../../data/collab.json");

/// What a sighting of a champion with Collab outside a group costs that group, against one per
/// sighting of a group's champion without it.
const COLLAB_WEIGHT: u32 = 3;
/// How far ahead of the next group the best one is once it's settled for good: one more misread, at
/// its worst, couldn't put another beside it.
const SETTLED_BY: u32 = COLLAB_WEIGHT + 1;

/// A set's Collab groups: one of `groups` gets the trait each game, `always` always has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollabGroups {
    pub set: u32,
    /// The lobby trait's id (`DA_Collab19`).
    #[serde(rename = "trait")]
    pub trait_id: String,
    /// Units that have it every game (Sona), in no group.
    pub always: Vec<String>,
    /// Where the list came from.
    pub source: String,
    /// Unit ids, each group distinct.
    pub groups: Vec<Vec<String>>,
    /// The groups each unit is in, by index: built from `groups` ([`CollabGroups::bundled`]).
    #[serde(skip)]
    members: BTreeMap<String, Vec<usize>>,
}

impl CollabGroups {
    /// The bundled groups (`data/collab.json`). Panics only if the file compiled into the
    /// binary doesn't parse, which a test rules out.
    pub fn bundled() -> Self {
        let mut g: Self =
            serde_json::from_str(BUNDLED_JSON).expect("the bundled data/collab.json parses");
        for (i, group) in g.groups.iter().enumerate() {
            for u in group {
                g.members.entry(u.clone()).or_default().push(i);
            }
        }
        g
    }

    /// The groups a unit is in, by index.
    fn groups_of(&self, unit_id: &str) -> &[usize] {
        self.members.get(unit_id).map_or(&[], Vec::as_slice)
    }

    /// The bundled groups when they fit this catalog: its set, its trait, and every unit in
    /// it. `None` for any other catalog: Collab then stays lobby-dependent.
    pub fn for_catalog(catalog: &Catalog) -> Option<Self> {
        let g = Self::bundled();
        let fits = g.set == catalog.set
            && catalog.trait_(&g.trait_id).is_some()
            && g.groups
                .iter()
                .flatten()
                .chain(&g.always)
                .all(|id| catalog.unit(id).is_some());
        fits.then_some(g)
    }

    fn in_any(&self, unit_id: &str) -> bool {
        !self.groups_of(unit_id).is_empty()
    }

    /// Everyone who can have it, each once, by id.
    pub fn everyone(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.members.keys().chain(&self.always).cloned().collect();
        ids.sort();
        ids
    }

    /// The group whose tooltip has these portraits: it and [`CollabGroups::always`], no more and
    /// no fewer. One may be unknown (`None`); no two groups are that alike.
    pub fn shown_by(&self, portraits: &[Option<String>]) -> Option<usize> {
        let known: BTreeSet<&String> = portraits.iter().flatten().collect();
        let shows = |group: &Vec<String>| {
            let has_it = |id: &&String| group.contains(id) || self.always.contains(id);
            portraits.len() == group.len() + self.always.len()
                && known.len() + 1 >= portraits.len()
                && known.iter().all(has_it)
        };
        self.groups.iter().position(shows)
    }

    /// What a champion's trait lines, as read, say about it and Collab: see the module docs.
    pub fn says(&self, catalog: &Catalog, unit_id: &str, lines: &[String]) -> Option<bool> {
        card_says(catalog, &self.trait_id, unit_id, lines)
    }
}

/// The length of the longest run two strings share.
fn common_run(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut best = 0;
    let mut prev = vec![0usize; b.len() + 1];
    for &ca in &a {
        let mut cur = vec![0usize; b.len() + 1];
        for (j, &cb) in b.iter().enumerate() {
            if ca == cb {
                cur[j + 1] = prev[j] + 1;
                best = best.max(cur[j + 1]);
            }
        }
        prev = cur;
    }
    best
}

/// Edit distance, for short words.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, &ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, &cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != cb))
                .min(prev[j + 1] + 1)
                .min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// A trait line reads as this trait name ([`name_key`]): it shares a run of the name's first five
/// letters or more ("Bodyguar", "JUggernau"), or, for a short name, holds a word one edit from
/// it ("KIDA" for K/DA).
fn line_is(line: &str, name: &str) -> bool {
    let n = name.chars().count();
    if n == 0 {
        return false;
    }
    if common_run(&name_key(line), name) >= n.min(5) {
        return true;
    }
    n <= 5
        && line.split_whitespace().map(name_key).any(|w| {
            let len = w.chars().count();
            len >= 3 && len.abs_diff(n) <= 1 && distance(&w, name) <= 1
        })
}

/// A line too short to be a trait: an icon read as a letter or two.
fn is_noise(line: &str) -> bool {
    name_key(line).chars().filter(|c| c.is_alphabetic()).count() <= 2
}

/// What a card's trait lines say about its champion and the lobby trait: `Some(true)` it has
/// it, `Some(false)` it doesn't, `None` the lines can't tell. See the module docs.
fn card_says(
    catalog: &Catalog,
    lobby_trait: &str,
    unit_id: &str,
    lines: &[String],
) -> Option<bool> {
    let unit = catalog.unit(unit_id)?;
    let lobby = catalog.trait_(lobby_trait)?;
    let lobby_name = name_key(&lobby.name);
    // "Collab" read as "Colla", "collag", "Q Collab": most of the name in one run.
    let lobby_run = lobby_name.chars().count().saturating_sub(1).max(4);
    if lines
        .iter()
        .any(|l| common_run(&name_key(l), &lobby_name) >= lobby_run)
    {
        return Some(true);
    }
    let own: Vec<String> = unit
        .traits
        .iter()
        .filter(|t| *t != lobby_trait)
        .filter_map(|t| catalog.trait_(t))
        .map(|t| name_key(&t.name))
        .collect();
    let mut placed = vec![false; lines.len()];
    for name in &own {
        let hit = lines
            .iter()
            .enumerate()
            .find(|(i, l)| !placed[*i] && line_is(l, name));
        match hit {
            Some((i, _)) => placed[i] = true,
            None => return None,
        }
    }
    let stray = lines.iter().zip(&placed).any(|(l, &p)| !p && !is_noise(l));
    (!stray).then_some(false)
}

/// Where the game's Collab group stands, for the planner UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The group the trait's tooltip showed.
    pub told: Option<usize>,
    /// Champions the shop or their panel showed with Collab, in catalog order.
    pub seen: Vec<String>,
    /// Champions they showed without it, in catalog order.
    pub ruled_out: Vec<String>,
    /// The evidence against the game's group (or, while none is settled, the groups left): 0
    /// when everything they have shown fits it. See the module docs.
    pub against: u32,
}

/// The arguments of `planner_collab_pick`: pick a group for this game, or (`None`) go back to
/// what the game shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollabPickArgs {
    pub group: Option<usize>,
}

/// What one game has shown of its Collab group, and the player's pick.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Collab {
    /// Sightings with Collab, per unit.
    collab: BTreeMap<String, u32>,
    /// Sightings without it, per unit.
    not: BTreeMap<String, u32>,
    /// The card each slot shows, as far as the shop has said: kept through hidden, moving and
    /// unread frames, ended by a settled empty slot, a confident read of another champion, or
    /// a reroll. A card counts once while it lasts, whatever it contributes.
    cards: [Option<Card>; SHOP_SLOTS],
    /// What the panel of each unit said: whether it has Collab.
    panels: BTreeMap<String, bool>,
    /// The group the trait's tooltip showed.
    told: Option<usize>,
    /// The shop and the panels leave no doubt of the group ([`SETTLED_BY`]).
    clear: bool,
    /// The last frame's shop was on screen: a reroll is every card changing in an open shop.
    was_visible: bool,
    /// The player's pick for this game.
    pub(crate) picked: Option<usize>,
}

/// One card in a slot, and what it has counted.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Card {
    /// The champion, or for a card several share ("Akali"), all of them: it contributes nothing
    /// but is still a card.
    id: String,
    /// What it counted: with Collab, without, or nothing yet.
    counted: Option<bool>,
    /// The trait lines last judged for it: the same lines again aren't judged again.
    judged: Option<Vec<String>>,
}

impl Collab {
    /// Counts what the frame's trusted, still, single-champion cards with read trait lines say;
    /// only a confirmed name ([`crate::ShopSlot::confirmed`]) counts. Returns whether the
    /// evidence changed, so the status needs working out again.
    pub fn note_shop(
        &mut self,
        groups: &CollabGroups,
        catalog: &Catalog,
        frame: &ShopFrame,
    ) -> bool {
        if !frame.visible {
            self.was_visible = false;
            return false;
        }
        if self.was_visible && frame.slots.iter().all(|s| s.changed) {
            // A reroll: every card is new, even one showing the same champion again.
            self.cards = Default::default();
        }
        self.was_visible = true;
        let mut changed = false;
        for (i, slot) in frame.slots.iter().enumerate() {
            if slot.changed {
                continue;
            }
            let trusted = slot.confidence >= MIN_CONFIDENCE;
            let id = match slot.kind {
                SlotKind::Empty => {
                    self.cards[i] = None;
                    continue;
                }
                SlotKind::Unknown => continue,
                _ if !trusted => continue,
                _ => slot.candidate_ids.join("|"),
            };
            let card = match &mut self.cards[i] {
                Some(card) if card.id == id => card,
                other => other.insert(Card {
                    id,
                    counted: None,
                    judged: None,
                }),
            };
            if slot.kind != SlotKind::Resolved || slot.candidate_ids.len() != 1 || !slot.confirmed {
                continue;
            }
            let Some(lines) = &slot.traits else { continue };
            let id = &slot.candidate_ids[0];
            if groups.always.contains(id) || !groups.in_any(id) {
                continue;
            }
            // A read with Collab stands, and lines already judged say nothing new.
            if card.counted == Some(true) || card.judged.as_ref() == Some(lines) {
                continue;
            }
            card.judged = Some(lines.clone());
            let Some(says) = card_says(catalog, &groups.trait_id, id, lines) else {
                continue;
            };
            if card.counted == Some(says) {
                continue;
            }
            // Read without Collab before, with it now: its count moves over.
            if card.counted.is_some()
                && let Some(n) = self.not.get_mut(id)
            {
                *n -= 1;
                if *n == 0 {
                    self.not.remove(id);
                }
            }
            card.counted = Some(says);
            let counts = if says {
                &mut self.collab
            } else {
                &mut self.not
            };
            *counts.entry(id.clone()).or_default() += 1;
            changed = true;
        }
        if changed {
            self.clear = self.is_clear(groups);
        }
        changed
    }

    /// Counts what a unit's panel said. Returns whether the evidence changed.
    pub fn note_panel(&mut self, groups: &CollabGroups, unit_id: &str, has: bool) -> bool {
        let known = self.panels.get(unit_id).copied();
        if groups.always.iter().any(|a| a == unit_id)
            || !groups.in_any(unit_id)
            || known == Some(true)
            || known == Some(has)
        {
            return false;
        }
        self.panels.insert(unit_id.to_owned(), has);
        self.clear = self.is_clear(groups);
        true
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

    /// Takes the group the trait's tooltip showed. Returns whether that's news.
    pub fn note_tooltip(&mut self, group: usize) -> bool {
        self.told.replace(group) != Some(group)
    }

    /// Sets the player's pick for this game, or (`None`) drops it.
    pub fn pick(&mut self, group: Option<usize>) {
        self.picked = group;
    }

    /// Forgets the game: the next one starts with every group possible.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Each unit seen with Collab (`has`) or without it, and how many times.
    fn sightings(&self, has: bool) -> BTreeMap<&str, u32> {
        let cards = if has { &self.collab } else { &self.not };
        let mut out: BTreeMap<&str, u32> = cards.iter().map(|(u, n)| (u.as_str(), *n)).collect();
        for (u, _) in self.panels.iter().filter(|(_, h)| **h == has) {
            *out.entry(u).or_default() += 1;
        }
        out
    }

    /// The evidence against each group: see the module docs.
    fn penalties(&self, groups: &CollabGroups) -> Vec<u32> {
        let with = self.sightings(true);
        let all: u32 = with.values().map(|n| n * COLLAB_WEIGHT).sum();
        let mut out = vec![all; groups.groups.len()];
        for (u, n) in with {
            for &g in groups.groups_of(u) {
                out[g] -= n * COLLAB_WEIGHT;
            }
        }
        for (u, n) in self.sightings(false) {
            for &g in groups.groups_of(u) {
                out[g] += n;
            }
        }
        out
    }

    pub fn status(&self, groups: &CollabGroups, catalog: &Catalog) -> CollabStatus {
        let penalties = self.penalties(groups);
        let best = penalties.iter().copied().min().unwrap_or(0);
        let left: Vec<usize> = (0..groups.groups.len())
            .filter(|&g| penalties[g] == best)
            .collect();
        let picked = self.picked.filter(|&g| g < groups.groups.len());
        let only = (left.len() == 1).then(|| left[0]);
        let group = picked.or(self.told).or(only);
        let in_catalog_order = |has: bool| -> Vec<String> {
            let sightings = self.sightings(has);
            let units = catalog.units.iter().map(|u| &u.id);
            units
                .filter(|id| sightings.contains_key(id.as_str()))
                .cloned()
                .collect()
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
    use crate::shop::{NormRect, ShopSlot};

    const COLLAB: &str = "DA_Collab19";

    fn set19() -> Catalog {
        let pack = include_str!("../tests/fixtures/setpack.set19.json");
        Catalog::from_setpack(&serde_json::from_str(pack).unwrap())
    }

    fn lines(s: &str) -> Vec<String> {
        s.split(" / ").map(str::to_owned).collect()
    }

    fn says(c: &Catalog, unit: &str, read: &str) -> Option<bool> {
        card_says(c, COLLAB, unit, &lines(read))
    }

    #[test]
    fn the_bundled_groups_fit_the_set19_catalog() {
        let c = set19();
        let g = CollabGroups::for_catalog(&c).expect("fits");
        assert_eq!(g.groups.len(), 40);
        assert!(g.groups.iter().all(|x| x.len() == 5 || x.len() == 6));
        assert_eq!(g.always, ["DA_Sona19"]);
        let mut distinct: Vec<Vec<String>> = g
            .groups
            .iter()
            .map(|x| {
                let mut x = x.clone();
                x.sort();
                x
            })
            .collect();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), 40);
    }

    /// Reads of real Set 19 shop cards (the dataset), as the reader's OCR gave them.
    #[test]
    fn real_card_reads_say_collab_not_collab_or_nothing() {
        let c = set19();
        // Collab, however it reads.
        assert_eq!(
            says(&c, "DA_Nasus19", "Classical / Bodyguar* / Q Collab"),
            Some(true)
        );
        assert_eq!(
            says(&c, "DA_Nasus19", "Classical / Bodyguar , / Q collag"),
            Some(true)
        );
        assert_eq!(
            says(&c, "DA_Yuumi19", "Illbeats / Encore / Q Colla"),
            Some(true)
        );
        assert_eq!(
            says(&c, "DA_Shyvana19", "Ionic 'p rl<— / Frontman / Q Collab"),
            Some(true)
        );
        // Every own trait read, nothing else: not Collab.
        assert_eq!(
            says(&c, "DA_Karthus19", "Pentakill / Arcanist"),
            Some(false)
        );
        assert_eq!(says(&c, "DA_Kayn19", "Heartstee / Slayer,"), Some(false));
        assert_eq!(
            says(&c, "DA_Braum19", "e Illbeats / Juggernaut"),
            Some(false)
        );
        assert_eq!(says(&c, "DA_Lillia19", "KIDA / Bodyguar"), Some(false));
        assert_eq!(
            says(&c, "DA_Ahri19", "WDA / Choreograffer"),
            None,
            "not in the catalog"
        );
        assert_eq!(says(&c, "DA_19_Ahri", "WDA / Choreograffer"), Some(false));
        assert_eq!(says(&c, "DA_Amumu19", "Emo"), Some(false));
        assert_eq!(
            says(&c, "DA_Yunara19", "Ionic Spar / Swiftstrike / O"),
            Some(false)
        );
        assert_eq!(
            says(&c, "DA_Malzahar19", "Composer:: / Prodigy"),
            Some(false)
        );
        // A line missed or too garbled: nothing.
        assert_eq!(says(&c, "DA_Draven19", "Trickshot"), None);
        assert_eq!(says(&c, "DA_Ezreal19", "å*éel"), None);
        assert_eq!(says(&c, "DA_Qiyana19", "Tru&Däm gets / Renegad"), None);
        // An unplaced line that could be a mangled Collab: nothing.
        assert_eq!(
            says(&c, "DA_Karthus19", "Pentakill / Arcanist / Q Co"),
            None
        );
        assert_eq!(says(&c, "DA_Karthus19", ""), None);
    }

    fn slot(id: &str, traits: Option<&str>) -> ShopSlot {
        ShopSlot {
            kind: SlotKind::Resolved,
            candidate_ids: vec![id.to_owned()],
            confidence: 1.0,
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
        assert_eq!(collab.not.get("DA_Katarina19"), Some(&1));
        // Another champion in the slot, then Katarina again: a new card.
        collab.note_shop(
            &g,
            &c,
            &shop(vec![slot("DA_Varus19", Some("Rock / Encore"))]),
        );
        collab.note_shop(&g, &c, &shop(vec![kat()]));
        assert_eq!(collab.not.get("DA_Katarina19"), Some(&2));

        let counts = |c: &Collab| (c.collab.clone(), c.not.clone());
        let before = counts(&collab);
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
        assert_eq!(counts(&collab), before);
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
            assert_eq!(collab.not.get("DA_Katarina19"), Some(&2));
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
        assert_eq!(collab.not.get("DA_Katarina19"), Some(&1));
        // A reroll that offers Katarina in the same slot again: a new card.
        let mut rerolled = shop(vec![kat()]);
        rerolled.slots.iter_mut().for_each(|s| s.changed = true);
        collab.note_shop(&g, &c, &rerolled);
        assert!(collab.note_shop(&g, &c, &shop(vec![kat()])));
        assert_eq!(collab.not.get("DA_Katarina19"), Some(&2));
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
        assert_eq!(collab.collab.get("DA_Nasus19"), Some(&1));
        assert_eq!(collab.not.get("DA_Nasus19"), None);
        // Another slot read without it first, then with it: the count moves over.
        collab.note_shop(&g, &c, &shop(vec![empty(), without()]));
        collab.note_shop(&g, &c, &shop(vec![empty(), with()]));
        assert_eq!(collab.collab.get("DA_Nasus19"), Some(&2));
        assert_eq!(collab.not.get("DA_Nasus19"), None);
        assert_eq!(collab.status(&g, &c).against, 0);
    }

    #[test]
    fn no_other_set19_trait_reads_as_collab() {
        let c = set19();
        for t in c.traits.iter().filter(|t| t.id != COLLAB) {
            let line = format!("Q {}", t.name);
            for u in c.units.iter().filter(|u| u.traits.contains(&t.id)) {
                assert_ne!(
                    card_says(&c, COLLAB, &u.id, std::slice::from_ref(&line)),
                    Some(true),
                    "{} reads as Collab",
                    t.name
                );
            }
        }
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
            let mut wrong = collab.clone();
            if collab.settled() {
                settled_after.get_or_insert(n + 1);
                for other in g.everyone() {
                    let mut wrong = collab.clone();
                    let sure = members.contains(&other);
                    wrong.panels.insert(other, !sure);
                    assert_eq!(wrong.status(&g, &c).group, Some(1));
                }
            }
            assert!(wrong.note_tooltip(1) && wrong.settled());
        }
        assert!(settled_after.is_some_and(|n| n > 1), "{settled_after:?}");
        collab.clear();
        assert!(!collab.settled());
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

    fn portraits(ids: &[String]) -> Vec<Option<String>> {
        ids.iter().cloned().map(Some).collect()
    }

    #[test]
    fn a_tooltip_shows_a_group_only_with_exactly_its_portraits() {
        let g = CollabGroups::for_catalog(&set19()).unwrap();
        for (i, group) in g.groups.iter().enumerate() {
            let shown = portraits(&[group.as_slice(), &g.always].concat());
            assert_eq!(g.shown_by(&shown), Some(i));
            for hidden in 0..shown.len() {
                let mut shown = shown.clone();
                shown[hidden] = None;
                assert_eq!(g.shown_by(&shown), Some(i), "one unknown");
                shown[(hidden + 1) % group.len()] = None;
                assert_eq!(g.shown_by(&shown), None, "two unknown");
            }
            assert_eq!(g.shown_by(&shown[1..]), None);
            assert_eq!(g.shown_by(&portraits(group)), None, "without Sona");
            let stranger = [shown, portraits(&["DA_Jax19".into()])].concat();
            assert_eq!(g.shown_by(&stranger), None);
        }
        assert_eq!(g.shown_by(&[]), None);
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
    fn the_players_pick_wins_and_a_new_game_forgets_everything() {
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
        collab.clear();
        assert_eq!(collab.status(&g, &c), fresh);
    }
}
