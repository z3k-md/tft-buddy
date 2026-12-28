//! Explorer: the strongest comps to play from the items and components a player has, and what each
//! comp's carry builds next.
//!
//! Loose components are paired every way they can be, and each comp takes the pairing that does best
//! in it. A comp's boards holding everything are compared with its other boards, and only comps
//! that commonly hold it are listed ([`listed`]): a handful of lucky boards say little.

mod carries;
mod crafting;
mod matching;
mod next;

use std::cmp::Reverse;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::Boards;
use super::file::CompName;
use super::numbers::{BoardNo, CompNo};
use super::tally::Tally;
use crate::stats::StatsLineup;
use carries::{Holder, Usual};
use crafting::Craft;
use matching::Matches;
use next::NextItems;

/// The most one selection may hold, and the most of it that may be components: eight pair up in
/// 105 ways.
const MAX_HELD: usize = 12;
const MAX_COMPONENTS: usize = 8;
/// How far a whole selection usually moves a comp's placement (a standard deviation).
const HELD_SPREAD: f64 = 0.25;
/// Fewest boards of a comp holding everything for it to be listed.
const MIN_BOARDS: u32 = 100;
/// The share of a comp's boards holding everything for it to be listed. What few boards hold at
/// all (an artifact, an emblem, four finished items) is asked of a comp only this fraction as
/// often as of the comp that holds it most.
const MIN_FIT: f64 = 0.1;
const MIN_FIT_OF_BEST: f64 = 1.0 / 3.0;
/// The threads one answer may use: the game is running beside it.
const THREADS: usize = 4;

/// The player holds more than Explorer takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("Explorer takes at most {MAX_HELD} picks, {MAX_COMPONENTS} of them components.")]
pub struct TooMany;

/// What the player has. Ids may repeat.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Holding {
    /// Finished items and emblems.
    pub items: Vec<String>,
    /// Loose components.
    pub components: Vec<String>,
    /// Champions the comp must field.
    pub units: Vec<String>,
}

impl Holding {
    fn ids(&self) -> impl Iterator<Item = &String> {
        self.items.iter().chain(&self.components).chain(&self.units)
    }

    /// With one `id` fewer.
    fn without(&self, id: &str) -> Self {
        let mut fewer = self.clone();
        for ids in [&mut fewer.items, &mut fewer.components, &mut fewer.units] {
            if let Some(at) = ids.iter().position(|i| i == id) {
                ids.remove(at);
                break;
            }
        }
        fewer
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Exploration {
    /// The ranked boards holding everything, with the components paired in any way.
    pub boards: u32,
    /// Best first.
    pub comps: Vec<CompFit>,
    /// Only when no comp is listed: what to let go of, the most comps then boards without it first.
    pub drops: Vec<Drop>,
}

/// A comp, and how it does with what the player has.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompFit {
    pub key: String,
    pub name: String,
    /// Its average placement, moved by what the player's items add to it.
    pub expected: f64,
    /// Its boards holding everything, and the share of its boards they are.
    pub games: u32,
    pub fit: f64,
    /// What to make of the components, and the ones left over.
    pub crafted: Vec<String>,
    pub left: Vec<String>,
    /// The board most played with the items on their usual carries; `None` when none repeats.
    pub lineup: Option<StatsLineup>,
    /// The champions usually holding the items, the one with the most first; one twice when two
    /// copies of it do. With no items, the comp's main carry.
    pub carries: Vec<Carry>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Carry {
    pub unit_id: String,
    pub item_ids: Vec<String>,
    /// What finishes its build, best first; none once it's finished.
    pub next: Vec<NextItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NextItem {
    pub item_id: String,
    /// Finished builds with it against those with something else.
    pub delta: f64,
    /// The share of finished builds with it.
    pub used: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Drop {
    pub id: String,
    /// The boards holding everything else.
    pub boards: u32,
}

/// A comp with the set that does best in it.
struct Pick {
    comp: CompNo,
    /// Where it is in [`Matches::sets`].
    set: usize,
    games: u32,
    fit: f64,
    expected: f64,
}

impl Pick {
    /// `with` are the comp's boards holding the set, among its `whole`.
    fn new(comp: CompNo, set: usize, with: &Tally, whole: &Tally) -> Self {
        let games = with.boards();
        let fit = f64::from(games) / f64::from(whole.boards().max(1));
        // The comp's average already holds the items' effect for the share of its boards that had
        // them.
        let moved = with
            .against_rest(whole)
            .map_or(0.0, |d| d.shrunk(HELD_SPREAD) * (1.0 - fit));
        Self {
            comp,
            set,
            games,
            fit,
            expected: whole.total().average().unwrap_or_default() + moved,
        }
    }
}

/// The comps to list, best first: enough boards, and holding the items often enough.
fn listed(mut picks: Vec<Pick>) -> Vec<Pick> {
    picks.retain(|p| p.games >= MIN_BOARDS);
    let best = picks.iter().map(|p| p.fit).fold(0.0, f64::max);
    let least = MIN_FIT.min(best * MIN_FIT_OF_BEST);
    picks.retain(|p| p.fit >= least);
    // One row a comp, with the set that does best in it.
    picks.sort_by(|a, b| a.expected.total_cmp(&b.expected));
    let mut seen = BTreeSet::new();
    picks.retain(|p| seen.insert(p.comp));
    picks
}

/// What a selection finds.
struct Found {
    matches: Matches,
    /// The boards holding any of the sets.
    boards: u32,
    picks: Vec<Pick>,
}

impl Boards {
    /// The strongest comps for what the player has, and what their carries build next.
    pub fn explore(&self, held: &Holding) -> Result<Exploration, TooMany> {
        if held.ids().count() > MAX_HELD || held.components.len() > MAX_COMPONENTS {
            return Err(TooMany);
        }
        let found = self.find(held);
        let drops = if found.picks.is_empty() {
            self.drops(held)
        } else {
            Vec::new()
        };
        Ok(Exploration {
            boards: found.boards,
            comps: self.fits(&found),
            drops,
        })
    }

    fn find(&self, held: &Holding) -> Found {
        let matches = Matches::new(self, held);
        let mut with = vec![vec![Tally::default(); self.comps.len()]; matches.sets.len()];
        let mut boards = 0;
        for b in self.all() {
            let mut holds = false;
            for set in matches.held_by(b) {
                holds = true;
                if let Some(comp) = self.comp_of(b) {
                    with[set][usize::from(comp.0)].add(self.finish(b));
                }
            }
            boards += u32::from(holds);
        }
        let mut picks = Vec::new();
        for (set, with) in with.iter().enumerate() {
            for (comp, (with, whole)) in with.iter().zip(&self.comps).enumerate() {
                picks.push(Pick::new(CompNo(comp as u8), set, with, &whole.tally));
            }
        }
        Found {
            matches,
            boards,
            picks: listed(picks),
        }
    }

    /// The comps listed without each thing held.
    fn drops(&self, held: &Holding) -> Vec<Drop> {
        let mut drops: Vec<(usize, Drop)> = Vec::new();
        let mut tried = BTreeSet::new();
        for id in held.ids() {
            if !tried.insert(id) {
                continue;
            }
            let Found { boards, picks, .. } = self.find(&held.without(id));
            if boards > 0 {
                let id = id.clone();
                drops.push((picks.len(), Drop { id, boards }));
            }
        }
        drops.sort_by_key(|(comps, d)| Reverse((*comps, d.boards)));
        drops.into_iter().map(|(_, d)| d).collect()
    }

    fn fits(&self, found: &Found) -> Vec<CompFit> {
        let Found { matches, picks, .. } = found;
        let usual = each(picks, |pick| {
            let boards = self.comp(pick.comp).boards.iter().copied();
            let holding: Vec<BoardNo> = boards.filter(|&b| matches.holds(b, pick.set)).collect();
            self.usual(&holding, &matches.sets[pick.set].items)
        });
        let holders = picks.iter().zip(&usual);
        let holders = holders.flat_map(|(p, usual)| usual.holders.iter().map(|h| (p.comp, h)));
        let next = NextItems::new(self, holders);

        let fit = |(pick, usual): (&Pick, Usual)| {
            let Craft { items, left } = matches.sets[pick.set].craft.clone();
            let CompName { key, name } = self.comp(pick.comp).name.clone();
            CompFit {
                key,
                name,
                expected: pick.expected,
                games: pick.games,
                fit: pick.fit,
                crafted: items,
                left,
                lineup: usual.lineup,
                carries: self.carries(pick.comp, usual.holders, &next),
            }
        };
        picks.iter().zip(usual).map(fit).collect()
    }

    /// The one with the most items first, then the one the comp most often gives a finished build.
    fn carries(&self, comp: CompNo, mut holders: Vec<Holder>, next: &NextItems) -> Vec<Carry> {
        holders.sort_by_key(|h| Reverse((h.items.len(), next.builds(comp, h))));
        let carry = |h: &Holder| Carry {
            unit_id: self.unit_id(h.unit).to_owned(),
            item_ids: h
                .items
                .iter()
                .map(|&i| self.item_id(i).to_owned())
                .collect(),
            next: next.best(self, comp, h),
        };
        holders.iter().map(carry).collect()
    }
}

/// `f` of each, worked out on a few threads.
fn each<T: Sync, R: Send>(of: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let share = of.len().div_ceil(THREADS).max(1);
    std::thread::scope(|scope| {
        let threads: Vec<_> = of
            .chunks(share)
            .map(|some| scope.spawn(|| some.iter().map(&f).collect::<Vec<R>>()))
            .collect();
        let done = threads
            .into_iter()
            .map(|t| t.join().expect("an Explorer thread panicked"));
        done.flatten().collect()
    })
}

#[cfg(test)]
mod tests {
    use super::super::items::THIEFS_GLOVES;
    use super::super::testing::{Sample, strings};
    use super::*;

    fn holding(items: &[&str], components: &[&str]) -> Holding {
        Holding {
            items: strings(items),
            components: strings(components),
            units: Vec::new(),
        }
    }

    /// `n` boards of a comp at level 8, placed `places` in turn, fielding units with their items.
    fn add(boards: &mut Sample, n: usize, comp: &str, places: &[u8], units: &[(&str, &[&str])]) {
        boards.add(n, comp, 8, places, units);
    }

    fn keys(e: &Exploration) -> Vec<&str> {
        e.comps.iter().map(|c| c.key.as_str()).collect()
    }

    #[test]
    fn a_comp_makes_what_does_best_in_it_and_shows_who_holds_it() {
        let mut b = Sample::default();
        add(
            &mut b,
            200,
            "ap",
            &[2, 3],
            &[("mage", &["gauntlet"]), ("tank", &["slayer"])],
        );
        add(&mut b, 200, "ap", &[4, 5], &[("mage", &["blade", "edge"])]);
        add(&mut b, 200, "ap", &[4, 5], &[("mage", &["x", "y"])]);
        add(
            &mut b,
            300,
            "ad",
            &[4, 5],
            &[("archer", &["blade", "edge"])],
        );
        add(&mut b, 300, "ad", &[4, 5], &[("archer", &["x", "y"])]);
        let e = b
            .boards()
            .explore(&holding(&[], &["sword", "bow", "glove", "rod"]))
            .unwrap();
        assert_eq!(e.boards, 700);
        assert_eq!(keys(&e), ["ap", "ad"]);
        let [ap, ad] = &e.comps[..] else { panic!() };
        assert_eq!(ap.crafted, ["gauntlet", "slayer"]);
        assert_eq!(ad.crafted, ["blade", "edge"]);
        assert_eq!((ap.games, ad.games), (200, 300));
        assert!((ad.fit - 0.5).abs() < 1e-9);
        let on = |c: &CompFit| {
            c.carries
                .iter()
                .map(|c| (c.unit_id.clone(), c.item_ids.join(" ")))
                .collect::<Vec<_>>()
        };
        assert_eq!(on(ad), [("archer".into(), "blade edge".into())]);
        assert_eq!(ap.carries.len(), 2);
        assert!(ap.expected < 4.0 && (ad.expected - 4.5).abs() < 0.01);
        assert_eq!(ad.lineup.as_ref().unwrap().unit_ids, ["archer"]);
    }

    #[test]
    fn two_of_an_item_take_two_copies() {
        let mut b = Sample::default();
        add(&mut b, 150, "one", &[4], &[("a", &["blade"])]);
        add(&mut b, 150, "stacked", &[4], &[("a", &["blade", "blade"])]);
        add(
            &mut b,
            150,
            "split",
            &[4],
            &[("b", &["blade"]), ("a", &["blade"])],
        );
        let e = b
            .boards()
            .explore(&holding(&["blade", "blade"], &[]))
            .unwrap();
        let mut on: Vec<_> = e
            .comps
            .iter()
            .map(|c| (c.key.as_str(), c.carries.len()))
            .collect();
        on.sort_unstable();
        assert_eq!(on, [("split", 2), ("stacked", 1)]);
        assert_eq!(e.boards, 300);
    }

    #[test]
    fn two_copies_of_a_champion_are_two_holders() {
        let [gloves, _] = THIEFS_GLOVES;
        let on = |copies: &[(&str, &[&str])], held: &[&str]| {
            let mut b = Sample::default();
            add(&mut b, 150, "comp", &[4], copies);
            let e = b.boards().explore(&holding(held, &[])).unwrap();
            let carries = e.comps[0].carries.iter();
            let mut on: Vec<_> = carries.map(|c| c.item_ids.join(" ")).collect();
            on.sort_unstable();
            on
        };
        let twins: &[(&str, &[&str])] = &[("a", &["blade"]), ("a", &["blade"])];
        assert_eq!(on(twins, &["blade", "blade"]), ["blade", "blade"]);
        // Nobody wears anything beside Thief's Gloves.
        let twins: &[(&str, &[&str])] = &[("a", &[gloves]), ("a", &["blade"])];
        assert_eq!(on(twins, &[gloves, "blade"]), [gloves, "blade"]);
        // All of it on one copy is one holder, the other copy or not.
        let twins: &[(&str, &[&str])] = &[("a", &["blade", "edge"]), ("a", &["slayer"])];
        assert_eq!(on(twins, &["blade", "edge"]), ["blade edge"]);
    }

    #[test]
    fn a_comp_that_seldom_holds_it_is_left_out_unless_every_comp_seldom_does() {
        let mut b = Sample::default();
        add(&mut b, 900, "usual", &[5], &[("a", &["blade"])]);
        add(&mut b, 100, "usual", &[1], &[("a", &["artifact"])]);
        add(&mut b, 100, "odd", &[1], &[("b", &["blade"])]);
        add(&mut b, 1900, "odd", &[5], &[("b", &["edge"])]);
        // Too few boards to say, however well they did.
        add(&mut b, 99, "rare", &[1], &[("c", &["blade"])]);
        let of = |item| keys(&b.boards().explore(&holding(&[item], &[])).unwrap()).join(" ");
        assert_eq!(of("blade"), "usual");
        assert_eq!(of("artifact"), "usual");
        add(&mut b, 1900, "scarce", &[5], &[("d", &["edge"])]);
        add(&mut b, 100, "scarce", &[5], &[("d", &["relic"])]);
        let e = b.boards().explore(&holding(&["relic"], &[])).unwrap();
        assert_eq!(keys(&e), ["scarce"]);
        assert!(e.drops.is_empty());
    }

    #[test]
    fn the_next_item_is_the_one_finished_builds_did_best_with() {
        let mut b = Sample::default();
        let build = |b: &mut Sample, n, place: &[u8], third| {
            add(b, n, "comp", place, &[("a", &["blade", "edge", third])]);
        };
        build(&mut b, 200, &[3, 4], "slayer");
        build(&mut b, 400, &[4, 5], "whisper");
        // A radiant or an emblem can't be made on purpose, and one odd build says nothing.
        build(&mut b, 200, &[1], "radiant");
        build(&mut b, 200, &[1], "jazz");
        build(&mut b, 5, &[1], "gunblade");
        // Unfinished.
        add(&mut b, 200, "comp", &[8], &[("a", &["blade", "edge"])]);
        let e = b
            .boards()
            .explore(&holding(&["edge"], &["bow", "rod"]))
            .unwrap();
        let carry = &e.comps[0].carries[0];
        assert_eq!(carry.item_ids.len(), 2);
        let next: Vec<_> = carry.next.iter().map(|n| n.item_id.as_str()).collect();
        assert_eq!(next, ["slayer", "whisper"]);
        let [slayer, whisper] = &carry.next[..] else {
            panic!()
        };
        assert!(slayer.delta < -0.5 && whisper.delta > 0.5, "{carry:?}");
        assert!((slayer.used - 200.0 / 605.0).abs() < 1e-9);
        // Three items are a finished build.
        let e = b
            .boards()
            .explore(&holding(&["blade", "edge", "whisper"], &[]))
            .unwrap();
        assert!(e.comps[0].carries[0].next.is_empty());
    }

    #[test]
    fn thiefs_gloves_finish_a_build_alone() {
        let mut b = Sample::default();
        let [gloves, _] = THIEFS_GLOVES;
        add(&mut b, 300, "comp", &[4], &[("a", &[gloves])]);
        let e = b.boards().explore(&holding(&[gloves], &[])).unwrap();
        assert!(e.comps[0].carries[0].next.is_empty());
        // They are what to build with nothing held, and never a second item.
        let e = b.boards().explore(&Holding::default()).unwrap();
        assert_eq!(e.comps[0].carries[0].next[0].item_id, gloves);
        add(&mut b, 300, "comp", &[4], &[("a", &["blade"])]);
        let e = b.boards().explore(&holding(&["blade"], &[])).unwrap();
        assert!(e.comps[0].carries[0].next.is_empty());
        // Of two champions with one item each, the one whose build it more often is comes first.
        add(
            &mut b,
            200,
            "two",
            &[4],
            &[("z", &["edge"]), ("y", &[gloves])],
        );
        let e = b.boards().explore(&holding(&["edge", gloves], &[]));
        let carries = &e.unwrap().comps[0].carries;
        assert_eq!([&carries[0].unit_id, &carries[1].unit_id], ["y", "z"]);
    }

    #[test]
    fn with_nothing_held_every_comp_shows_its_main_carry() {
        let mut b = Sample::default();
        let full: &[&str] = &["blade", "edge", "slayer"];
        add(
            &mut b,
            120,
            "late",
            &[5],
            &[("tank", &["edge"]), ("a", full)],
        );
        add(&mut b, 120, "strong", &[3], &[("b", full), ("tank", &[])]);
        let e = b.boards().explore(&Holding::default()).unwrap();
        assert_eq!(keys(&e), ["strong", "late"]);
        assert_eq!(e.comps[1].carries[0].unit_id, "a");
        assert_eq!(e.comps[1].carries[0].next.len(), 3);
        let units = strings(&["b"]);
        let e = b
            .boards()
            .explore(&Holding {
                units,
                ..Holding::default()
            })
            .unwrap();
        assert_eq!(keys(&e), ["strong"]);
    }

    #[test]
    fn with_no_comp_left_it_says_what_to_let_go_of() {
        let mut b = Sample::default();
        add(&mut b, 200, "comp", &[4], &[("a", &["blade", "edge"])]);
        add(&mut b, 10, "comp", &[4], &[("a", &["blade", "artifact"])]);
        let e = b
            .boards()
            .explore(&holding(&["blade", "artifact"], &["glove", "sword"]))
            .unwrap();
        assert!(e.comps.is_empty() && e.boards == 0);
        let drops: Vec<_> = e.drops.iter().map(|d| (d.id.as_str(), d.boards)).collect();
        assert_eq!(drops, [("artifact", 200), ("glove", 10), ("sword", 10)]);
        // An id on none of the boards.
        let e = b
            .boards()
            .explore(&holding(&["blade", "gone"], &[]))
            .unwrap();
        assert_eq!(e.drops.len(), 1);
    }
}
