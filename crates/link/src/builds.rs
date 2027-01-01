//! A unit's item builds and its next item, given the items it already holds, ranked from the stats
//! pack.
//!
//! Placements are of final boards: a delta says how boards with that build placed against boards
//! with other finished builds on the same unit, never what an item will do.
//!
//! Two others rank a champion's builds, from the ranked boards themselves. The pack's builds come
//! without their boards, so these are plain averages over every game, set back by their noise, and
//! are here without any boards. An opened board's ([`crate::Boards::breakdown`]) are of the boards
//! close to it, and Explorer's ([`crate::Boards::explore`]) of those with all that was typed: far
//! fewer, so each leans on more than how the build placed.

use std::collections::BTreeMap;

use serde::Serialize;
use ts_rs::TS;

use crate::boards::THIEFS_GLOVES;
use crate::stats::{PLACEMENT_VARIANCE, StatsBuild, StatsPack};

/// Rows on fewer copies than this say next to nothing: they come last, most played first.
const MIN_COPIES: u32 = 25;
/// Rows on fewer copies than this rank after every one on more.
pub const THIN_COPIES: u32 = 100;
const MAX_BUILDS: usize = 20;
/// Thin builds are listed only to bring the list up to this many.
const FEW_BUILDS: usize = 6;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Builds {
    pub unit_id: String,
    pub holding: Vec<String>,
    /// Every copy of the unit with three finished items; `None` when the pack has none.
    pub average: Option<Outcome>,
    /// The copies holding every held item; `None` when the pack has none.
    pub held: Option<Outcome>,
    /// Whole builds around the held items.
    pub builds: Vec<BuildRow>,
    /// Every item to add to the held ones that some copy did add, best first.
    pub items: Vec<BuildRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
pub struct Outcome {
    pub count: u32,
    pub avg_place: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct BuildRow {
    /// One item, or a whole build: the held items first, as held, then the rest. Thief's Gloves are
    /// a whole build alone.
    pub item_ids: Vec<String>,
    /// Copies that held it.
    pub count: u32,
    pub avg_place: f64,
    /// `avg_place` minus that of every copy the rows were ranked among. Lower is better.
    pub delta: f64,
    /// On fewer than [`THIN_COPIES`].
    pub thin: bool,
}

impl Builds {
    /// `unit_id`'s, for the items it holds: up to three, by id, the same one more than once if
    /// need be.
    ///
    /// Only copies that finished with three craftable items count. With three held there is no
    /// next item, so the rows are the choices for the third, the held one among them, and only
    /// `held` is about all three.
    pub fn of(pack: &StatsPack, unit_id: &str, holding: &[String]) -> Builds {
        let finished = pack.builds.get(unit_id).map_or(&[][..], Vec::as_slice);
        let mut answer = Builds {
            unit_id: unit_id.to_owned(),
            holding: holding.to_vec(),
            average: Placements::of(finished).outcome(),
            held: None,
            builds: Vec::new(),
            items: Vec::new(),
        };
        // Nothing is built around an item the pack doesn't know, or around four.
        let Some(held) = numbers(pack, holding).filter(|held| held.len() <= 3) else {
            return answer;
        };
        let kept = &held[..held.len().min(2)];

        let mut among = Placements::default();
        let mut all_held = Placements::default();
        let mut by_build: BTreeMap<Vec<u32>, Placements> = BTreeMap::new();
        let mut by_item: BTreeMap<Vec<u32>, Placements> = BTreeMap::new();
        for build in finished {
            let Some(mut rest) = beyond(built(pack, build), kept) else {
                continue;
            };
            among.add(build);
            if beyond(&rest, &held[kept.len()..]).is_some() {
                all_held.add(build);
            }
            by_build
                .entry([kept, &rest].concat())
                .or_default()
                .add(build);
            // A, A, B with A held is a copy that added A and one that added B, once each.
            rest.dedup();
            for item in rest {
                by_item.entry(vec![item]).or_default().add(build);
            }
        }

        answer.held = all_held.outcome();
        answer.items = rank(pack, by_item, among.average());
        answer.builds = rank(pack, by_build, among.average());
        let solid = answer.builds.iter().filter(|r| !r.thin).count();
        answer.builds.truncate(solid.clamp(FEW_BUILDS, MAX_BUILDS));
        answer
    }

    /// Every unit's, holding nothing.
    pub fn all(pack: &StatsPack) -> Vec<Builds> {
        let units = pack.builds.keys();
        units.map(|id| Builds::of(pack, id, &[])).collect()
    }

    /// The three items each unit does best with, by unit id: its first build of `all` but for
    /// Thief's Gloves, which are what a unit gets when there is nothing better to give it. A unit
    /// rarely built gets the three it was given most.
    pub fn preferred(all: &[Builds]) -> BTreeMap<String, Vec<String>> {
        let best = |of: &Builds| {
            let three = of.builds.iter().find(|b| b.item_ids.len() == 3)?;
            Some((of.unit_id.clone(), three.item_ids.clone()))
        };
        all.iter().filter_map(best).collect()
    }
}

/// `ids` as the pack numbers its items; `None` when it lacks one.
fn numbers(pack: &StatsPack, ids: &[String]) -> Option<Vec<u32>> {
    let number = |id| pack.items.iter().position(|i| i == id).map(|at| at as u32);
    ids.iter().map(number).collect()
}

/// The items of `build` that somebody built: Thief's Gloves made up the other two.
fn built<'a>(pack: &StatsPack, build: &'a StatsBuild) -> &'a [u32] {
    let is_gloves = |&i: &u32| THIEFS_GLOVES.contains(&pack.items[i as usize].as_str());
    match build.items.iter().position(is_gloves) {
        Some(at) => &build.items[at..=at],
        None => &build.items,
    }
}

/// What `build` holds beyond `held`; `None` when it lacks one of them. An item held twice needs two
/// copies of it.
fn beyond(build: &[u32], held: &[u32]) -> Option<Vec<u32>> {
    let mut rest = build.to_vec();
    for h in held {
        rest.remove(rest.iter().position(|r| r == h)?);
    }
    Some(rest)
}

/// How the copies counted so far placed.
#[derive(Default, Clone, Copy)]
struct Placements {
    count: u32,
    sum: u64,
}

impl Placements {
    fn of(builds: &[StatsBuild]) -> Self {
        let mut all = Self::default();
        builds.iter().for_each(|b| all.add(b));
        all
    }

    fn add(&mut self, build: &StatsBuild) {
        self.count += build.copies;
        self.sum += u64::from(build.place_sum);
    }

    fn average(self) -> f64 {
        self.sum as f64 / f64::from(self.count.max(1))
    }

    fn outcome(self) -> Option<Outcome> {
        (self.count > 0).then(|| Outcome {
            count: self.count,
            avg_place: self.average(),
        })
    }
}

/// Best first on `delta` plus its noise, so a big delta on few copies doesn't outrank a solid one
/// on many. Rows under [`THIN_COPIES`] follow, ranked the same way, then those under
/// [`MIN_COPIES`], most played first.
fn rank(pack: &StatsPack, groups: BTreeMap<Vec<u32>, Placements>, average: f64) -> Vec<BuildRow> {
    let mut rows: Vec<BuildRow> = groups
        .into_iter()
        .map(|(items, placed)| BuildRow {
            item_ids: items
                .iter()
                .map(|&i| pack.items[i as usize].clone())
                .collect(),
            count: placed.count,
            avg_place: placed.average(),
            delta: placed.average() - average,
            thin: placed.count < THIN_COPIES,
        })
        .collect();
    let noise = |r: &BuildRow| (PLACEMENT_VARIANCE / f64::from(r.count)).sqrt();
    let band_and_score = |r: &BuildRow| match r.count {
        THIN_COPIES.. => (0, r.delta + noise(r)),
        MIN_COPIES.. => (1, r.delta + noise(r)),
        n => (2, -f64::from(n)),
    };
    rows.sort_by(|a, b| {
        let ((band, score), (other_band, other_score)) = (band_and_score(a), band_and_score(b));
        band.cmp(&other_band)
            .then(score.total_cmp(&other_score))
            .then(b.count.cmp(&a.count))
            .then_with(|| a.item_ids.cmp(&b.item_ids))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of rows as the server sends them: three items, the copies and their places added up.
    fn pack(rows: Vec<[u32; 5]>) -> StatsPack {
        StatsPack {
            schema: 1,
            set: 19,
            patch: "19.2".into(),
            platform: "na1".into(),
            lobby_floor_score: 0,
            rank: None,
            rank_by: Default::default(),
            average: None,
            patch_start_ms: 0,
            newest_game_ms: 0,
            generated_ms: 0,
            sampled_boards: 0,
            comps: vec![],
            items: ["A", "B", "C", "D", "E"].map(String::from).to_vec(),
            builds: BTreeMap::from([(
                "U".to_owned(),
                rows.into_iter().map(StatsBuild::from).collect(),
            )]),
            emblems: vec![],
            collab: None,
            finishes: None,
            explorer: None,
        }
    }

    /// A,A,B: 200 copies at 3.0; A,B,C: 400 at 4.0; B,C,D: 400 at 5.0.
    fn three_builds() -> StatsPack {
        pack(vec![
            // Not in order, as the server never sends one.
            [0, 1, 0, 200, 600],
            [0, 1, 2, 400, 1600],
            [1, 2, 3, 400, 2000],
        ])
    }

    fn held(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    fn ids(rows: &[BuildRow]) -> Vec<String> {
        rows.iter().map(|r| r.item_ids.join("")).collect()
    }

    #[test]
    fn next_items_count_each_copy_once_per_distinct_item_beyond_the_held_ones() {
        let b = Builds::of(&three_builds(), "U", &held(&["A"]));
        assert_eq!(b.average.unwrap().count, 1000);
        // Copies holding A: the first two rows.
        let with = b.held.unwrap();
        assert_eq!(with.count, 600);
        assert!((with.avg_place - 2200.0 / 600.0).abs() < 1e-9);
        let by = |id: &str| b.items.iter().find(|r| r.item_ids == [id]).unwrap();
        // B is in both rows (A,A,B adds to A and B once each; A,B,C to B and C).
        assert_eq!(by("B").count, 600);
        assert_eq!(by("A").count, 200);
        assert_eq!(by("C").count, 400);
        // Against the copies holding A, not every copy of the unit.
        assert!((by("C").delta - (4.0 - 2200.0 / 600.0)).abs() < 1e-9);
        assert_eq!(b.items.len(), 3, "no copy with A held D");
        // Whole builds start with what is held.
        assert_eq!(ids(&b.builds), ["AAB", "ABC"]);
    }

    #[test]
    fn two_held_rank_the_third_and_the_same_one_twice_needs_two_copies() {
        let p = three_builds();
        let b = Builds::of(&p, "U", &held(&["B", "A"]));
        assert_eq!(b.held.unwrap().count, 600);
        assert_eq!(ids(&b.items), ["A", "C"]);
        assert_eq!(ids(&b.builds), ["BAA", "BAC"]);
        let b = Builds::of(&p, "U", &held(&["A", "A"]));
        assert_eq!(b.held.unwrap().count, 200);
        assert_eq!(ids(&b.items), ["B"]);
    }

    #[test]
    fn three_held_still_rank_the_choices_for_the_third() {
        let p = pack(vec![[0, 0, 1, 200, 600], [0, 1, 2, 400, 1600]]);
        let b = Builds::of(&p, "U", &held(&["A", "B", "C"]));
        assert_eq!(b.held.unwrap().count, 400);
        assert_eq!(ids(&b.items), ["A", "C"]);
        assert_eq!(ids(&b.builds), ["ABA", "ABC"]);
        // Three no copy finished with: nothing for them, the choices still there.
        let b = Builds::of(&p, "U", &held(&["A", "B", "D"]));
        assert_eq!(b.held, None);
        assert_eq!(ids(&b.items), ["A", "C"]);
    }

    #[test]
    fn rows_rank_on_delta_plus_noise_then_thin_ones_then_the_barely_played() {
        // 1.0 on 40 copies, 3.9 on 2000, 3.85 on just enough not to be thin, 4.6 on 1000, and 1.0
        // on 10.
        let p = pack(vec![
            [0, 1, 2, 40, 40],
            [0, 1, 3, 2000, 7800],
            [0, 1, 4, 100, 385],
            [1, 2, 3, 1000, 4600],
            [0, 0, 0, 10, 10],
        ]);
        let b = Builds::of(&p, "U", &[]);
        assert_eq!(ids(&b.builds), ["ABD", "ABE", "BCD", "ABC", "AAA"]);
        assert_eq!(
            b.builds.iter().map(|r| r.thin).collect::<Vec<_>>(),
            [false, false, false, true, true]
        );
    }

    #[test]
    fn up_to_twenty_solid_builds_are_listed_and_thin_ones_only_fill_the_list_to_six() {
        let every = |copies: u32| -> Vec<[u32; 5]> {
            let to_e = |from: u32| from..5;
            to_e(0)
                .flat_map(|a| to_e(a).flat_map(move |b| to_e(b).map(move |c| [a, b, c])))
                .map(|[a, b, c]| [a, b, c, copies, 4 * copies])
                .collect()
        };
        let listed = |rows| {
            let rows = Builds::of(&pack(rows), "U", &[]).builds;
            (rows.len(), rows.iter().filter(|r| r.thin).count())
        };
        assert_eq!(listed(every(200)), (20, 0));
        let solid_first = |solid: usize| [&every(200)[..solid], &every(40)[solid..]].concat();
        assert_eq!(listed(solid_first(2)), (6, 4));
        assert_eq!(listed(solid_first(10)), (10, 0));
    }

    #[test]
    fn thiefs_gloves_are_a_whole_build_alone() {
        let mut p = pack(vec![
            [0, 1, 2, 200, 800],
            [0, 1, 4, 150, 450],
            [2, 3, 4, 150, 450],
        ]);
        p.items[4] = THIEFS_GLOVES[0].into();
        let b = Builds::of(&p, "U", &[]);
        assert_eq!(ids(&b.builds), [THIEFS_GLOVES[0], "ABC"]);
        assert_eq!(b.builds[0].count, 300);
        assert_eq!(
            b.items.iter().map(|r| r.count).collect::<Vec<_>>(),
            [300, 200, 200, 200]
        );
        // Nothing goes beside them, and what they made up was never built.
        let b = Builds::of(&p, "U", &held(&[THIEFS_GLOVES[0]]));
        assert_eq!((b.held.unwrap().count, b.items.len()), (300, 0));
        assert_eq!(Builds::of(&p, "U", &held(&["D"])).held, None);
    }

    #[test]
    fn the_preferred_items_are_the_best_three_and_never_thiefs_gloves() {
        let preferred = |rows| {
            let mut p = pack(rows);
            p.items[4] = THIEFS_GLOVES[0].into();
            Builds::preferred(&Builds::all(&p))
                .remove("U")
                .map(|ids| ids.join(""))
        };
        // The gloves place best, then B,C,D.
        let rows = vec![
            [0, 1, 4, 900, 900],
            [0, 1, 2, 400, 1800],
            [1, 2, 3, 400, 1600],
        ];
        assert_eq!(preferred(rows).as_deref(), Some("BCD"));
        // On a handful of copies, the most played.
        let few = vec![[0, 1, 4, 900, 900], [0, 1, 2, 3, 3], [1, 2, 3, 9, 45]];
        assert_eq!(preferred(few).as_deref(), Some("BCD"));
        assert_eq!(preferred(vec![[0, 1, 4, 900, 900]]), None);
    }

    #[test]
    fn unknown_units_and_items_give_nothing() {
        let p = pack(vec![[0, 1, 2, 300, 1200]]);
        assert_eq!(Builds::of(&p, "V", &[]).average, None);
        // Not in the pack, in no build, unknown after two that are in one, and one too many.
        for ids in [&["Z"][..], &["D"], &["A", "B", "Z"], &["A", "B", "C", "A"]] {
            let b = Builds::of(&p, "U", &held(ids));
            assert_eq!(b.average.unwrap().count, 300);
            assert_eq!(b.held, None);
            assert!(b.items.is_empty() && b.builds.is_empty(), "{ids:?}");
        }
    }
}
