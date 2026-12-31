//! The benchmark the pipelines are scored on: how a reading is compared with its label, which
//! cuts there are, and which are held out.
//!
//! The labelled cuts and the tools that label and score them aren't published; the locked cases
//! (`tests/cases.rs`) are held to the same comparison.
//!
//! # Held out
//!
//! Whole matches are held out, those whose folder holds a [`HELD_OUT_MARK`] file: tune a
//! pipeline on the rest and check a change on these before keeping it. A match shares its board
//! skin, its players' names and its augments across all its cuts, so cuts of one match on both
//! sides would flatter every score. Mark a match before anyone tunes on it, and never read its
//! misses to decide a fix: once they've been studied it's one more tuning match.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::collector::MIN_GAP_MS;
use crate::cut::{Cut, Region};
use crate::panel;
use crate::pipelines;
use crate::pipelines::board::{BoardPipeline, Phase, ROUND_FRESH_MS, RoundKind};
use crate::rules::LAST_ROUND;
use crate::state::{Reading, Stage};

/// How one reading compares with its label: whole, and in fields right out of fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compare {
    pub exact: bool,
    pub fields_right: u32,
    pub fields_total: u32,
}

/// Compares a reading's values with a label of `region`. The board counts its units as a
/// multiset of place and star, order and names aside; every other region compares whole, and
/// field by field.
pub fn compare(region: Region, expect: &Value, got: &Value) -> Compare {
    if region == Region::Board {
        return compare_board(expect, got);
    }
    let (want, have) = (leaves(expect), leaves(got));
    Compare {
        exact: expect == got,
        fields_right: want.iter().filter(|(k, v)| have.get(*k) == Some(v)).count() as u32,
        fields_total: want.len() as u32,
    }
}

/// A board's units as a multiset of (place, star), or `None` for no planning board. Order
/// means nothing on a board, and names wait for the identifier: the label keeps them for it.
pub fn board_units(v: &Value) -> Option<BTreeMap<(String, Option<u64>), u32>> {
    let mut out = BTreeMap::new();
    for u in v.get("units")?.as_array()? {
        let place = u
            .get("place")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let star = u.get("star").and_then(Value::as_u64);
        *out.entry((place, star)).or_default() += 1;
    }
    Some(out)
}

/// Exact when the multisets match (no board against no board too). Fields are the units
/// matched out of the larger side's count: with a board on one side only, none out of that
/// side's count; with none on either, one out of one. A count is never below one.
fn compare_board(expect: &Value, got: &Value) -> Compare {
    let count = |m: &BTreeMap<_, u32>| m.values().sum::<u32>();
    match (board_units(expect), board_units(got)) {
        (None, None) => Compare {
            exact: true,
            fields_right: 1,
            fields_total: 1,
        },
        (Some(want), Some(have)) => {
            let matched = want
                .iter()
                .map(|(k, n)| (*n).min(have.get(k).copied().unwrap_or(0)))
                .sum();
            Compare {
                exact: want == have,
                fields_right: matched,
                fields_total: count(&want).max(count(&have)).max(1),
            }
        }
        (want, have) => Compare {
            exact: false,
            fields_right: 0,
            fields_total: want.or(have).map_or(0, |m| count(&m)).max(1),
        },
    }
}

/// The row the player list's names are scored in, apart from the rest of the list.
pub const NAMES: &str = "names";

/// The row a board under one of the game's panels is scored in, apart from the rest: the gate lets
/// none of them through, so what's lost under one says nothing of how boards read live.
pub const COVERED: &str = "covered";

/// A reading's scores, by the row each goes in. Every region has one, but the player list has two:
/// "players" for its rows, HP and which is the local player's, and [`NAMES`] for the names. A
/// name takes text recognition of any script and a wrong one costs little, so it mustn't hide how
/// the numbers are doing.
pub fn scores(region: Region, expect: &Value, got: &Value) -> Vec<(&'static str, Compare)> {
    if region != Region::Players {
        return vec![(region.name(), compare(region, expect, got))];
    }
    let mut out = vec![(
        region.name(),
        compare(region, &without_names(expect), &without_names(got)),
    )];
    let want = names(expect);
    if !want.is_empty() {
        let read = names(got);
        let right = want.iter().filter(|(slot, n)| read.get(*slot) == Some(n));
        let right = right.count();
        out.push((
            NAMES,
            Compare {
                exact: right == want.len(),
                fields_right: right as u32,
                fields_total: want.len() as u32,
            },
        ));
    }
    out
}

/// A player list's names by slot, those that can be read: not the local player's row, which shows
/// none, nor one that's covered.
fn names(list: &Value) -> BTreeMap<u64, &str> {
    let rows = list["players"].as_array().into_iter().flatten();
    rows.filter(|r| r["you"] != true)
        .filter_map(|r| Some((r["slot"].as_u64()?, r["name"].as_str()?)))
        .collect()
}

fn without_names(list: &Value) -> Value {
    let mut list = list.clone();
    let rows = list["players"].as_array_mut().into_iter().flatten();
    for row in rows.filter_map(Value::as_object_mut) {
        row.remove("name");
    }
    list
}

/// Reads saved cuts the way they're scored: each alone, by a new pipeline, a board cut in the
/// kind of round it was captured in.
pub struct CutReader {
    ocr: Arc<dyn TextReader>,
    /// Each match's stage cuts, `(t_ms, round)`: the round labelled, or else read.
    stages: BTreeMap<String, Vec<(u64, Option<Stage>)>>,
}

/// What a [`CutReader`] made of a cut.
pub struct CutRead {
    pub reading: Reading,
    /// Whether the cut can be scored. A board cut kept before cuts saved their round, in a match
    /// whose stage cuts don't tell it either, can't when the reader asks for the round: live, the
    /// stage lane would have told it.
    pub fair: bool,
    /// Whether it's a board with a panel over it, which the gate keeps from the reader
    /// ([`COVERED`]).
    pub covered: bool,
}

impl CutReader {
    /// A reader of the cuts in `pngs`, reading text with `ocr`.
    pub fn new(ocr: Arc<dyn TextReader>, pngs: &[PathBuf]) -> Self {
        let mut stages: BTreeMap<String, Vec<(u64, Option<Stage>)>> = BTreeMap::new();
        for png in pngs {
            if let Some(seen) = stage_in(png) {
                stages.entry(game_of(png)).or_default().push(seen);
            }
        }
        Self { ocr, stages }
    }

    /// Reads one cut, with the JSON saved beside it.
    pub fn read(&self, png: &Path, cut: &Cut, json: &Value) -> CutRead {
        if cut.region() != Region::Board {
            return CutRead {
                reading: pipelines::make(cut.region(), self.ocr.clone()).read(cut),
                fair: true,
                covered: false,
            };
        }
        let saved: Option<RoundKind> =
            serde_json::from_value(json["reading"]["round"].clone()).ok();
        let round = saved.unwrap_or_else(|| {
            self.stages
                .get(&game_of(png))
                .map_or(RoundKind::Unknown, |s| round_at(s, cut.meta.t_ms))
        });
        let (board, phase) = BoardPipeline::default().read_in(cut, round);
        CutRead {
            fair: saved.is_some() || phase != Phase::Unsure,
            covered: panel::covers(&cut.image, cut.screen().scale),
            reading: Reading::Board {
                board,
                phase,
                round,
            },
        }
    }
}

/// When a stage cut was captured and the round it shows, as labelled or else read; `None` for a cut
/// of anything else.
pub fn stage_in(png: &Path) -> Option<(u64, Option<Stage>)> {
    let t_ms = cut_id(png).strip_prefix("stage/")?.parse().ok()?;
    let json = std::fs::read_to_string(png.with_extension("json")).ok()?;
    let json: Value = serde_json::from_str(&json).ok()?;
    let value = json.get("expect").unwrap_or(&json["values"]);
    let stage = serde_json::from_value(value["stage"].clone());
    Some((t_ms, stage.ok().flatten()))
}

/// The kind of round on at `t_ms` in a match, by the match's stage cuts (`(t_ms, round)`, the
/// round labelled or else read, `None` for none): what a board cut was read in, for a cut kept
/// before board cuts saved it. A round seen within [`ROUND_FRESH_MS`] of the cut counts, as live.
/// Between two rounds seen further off it's their kind if every round from one to the other is
/// of that kind. It's the earlier one's if the later comes next after it and more than
/// [`STAGE_GAP_MS`] later: the collector would have kept the later one sooner had it begun sooner.
/// Before the first round seen it's stage 1 when that round is 2-1 and at least
/// [`STAGE_1_BEFORE_MS`] after the cut. Anything else is unknown.
pub fn round_at(stages: &[(u64, Option<Stage>)], t_ms: u64) -> RoundKind {
    let mut known: Vec<(u64, Stage)> = stages.iter().filter_map(|&(t, s)| Some((t, s?))).collect();
    known.sort_by_key(|&(t, _)| t);
    if let Some(&(_, s)) = known
        .iter()
        .filter(|(t, _)| t.abs_diff(t_ms) <= ROUND_FRESH_MS)
        .min_by_key(|(t, _)| t.abs_diff(t_ms))
    {
        return RoundKind::of(s);
    }
    let before = known.iter().rev().find(|(t, _)| *t <= t_ms);
    let after = known.iter().find(|(t, _)| *t > t_ms);
    match (before, after) {
        (Some(&(from, a)), Some(&(to, b))) => match rounds_kind(a, b) {
            RoundKind::Unknown if comes_next(a, b) && to - from > STAGE_GAP_MS => RoundKind::of(a),
            kind => kind,
        },
        (None, Some(&(t, b))) if (b.stage, b.round) == (2, 1) && t - t_ms >= STAGE_1_BEFORE_MS => {
            RoundKind::Pve
        }
        _ => RoundKind::Unknown,
    }
}

/// How long before the first 2-1 seen a cut must be to count as stage 1's: longer than the
/// collector's least gap between two stage cuts and 2-1's planning together.
pub const STAGE_1_BEFORE_MS: u64 = 30_000;

/// Longer than the collector goes without keeping a stage cut that shows a new round.
const STAGE_GAP_MS: u64 = MIN_GAP_MS + 2_500;

/// Whether `b` is the round after `a`.
fn comes_next(a: Stage, b: Stage) -> bool {
    a.round == LAST_ROUND && (b.stage, b.round) == (a.stage + 1, 1)
        || a.round < LAST_ROUND && (b.stage, b.round) == (a.stage, a.round + 1)
}

/// The kind of every round from `a` to `b`, when they share one.
fn rounds_kind(a: Stage, b: Stage) -> RoundKind {
    let kind = RoundKind::of(a);
    let mut at = a;
    for _ in 0..12 {
        if RoundKind::of(at) != kind {
            return RoundKind::Unknown;
        }
        if at == b {
            return kind;
        }
        at = if at.round < LAST_ROUND {
            Stage {
                stage: at.stage,
                round: at.round + 1,
            }
        } else {
            Stage {
                stage: at.stage + 1,
                round: 1,
            }
        };
    }
    RoundKind::Unknown
}

/// What a label of `region` says, as a string two labels share when they mean the same: for
/// the board, its units' places and stars.
pub fn label_key(region: Region, expect: &Value) -> String {
    if region == Region::Board {
        return format!("{:?}", board_units(expect));
    }
    expect.to_string()
}

/// Every value in a reading by its path. A list of players lines up by slot, so one missed row
/// doesn't count every row after it as wrong.
fn leaves(v: &Value) -> BTreeMap<String, Value> {
    fn walk(v: &Value, path: String, out: &mut BTreeMap<String, Value>) {
        match v {
            Value::Object(m) => m
                .iter()
                .for_each(|(k, v)| walk(v, format!("{path}.{k}"), out)),
            Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    let key = item
                        .get("slot")
                        .map_or(i.to_string(), |s| format!("slot{s}"));
                    walk(item, format!("{path}[{key}]"), out);
                }
            }
            _ => {
                out.insert(path, v.clone());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(v, String::new(), &mut out);
    out
}

/// Where dev builds keep what they collect. It isn't in the app's own folders, so nothing that clears
/// those takes it along.
pub fn collected() -> PathBuf {
    let caches = if cfg!(target_os = "macos") {
        Path::new(&std::env::var_os("HOME").unwrap_or_default()).join("Library/Caches")
    } else {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
    };
    caches.join("tft-buddy-lab")
}

/// Where dev builds collect their cuts.
pub fn dataset() -> PathBuf {
    collected().join("dataset")
}

/// The cuts (`.png` with a `.json` beside it) under `dir`, sorted. Dot folders are skipped:
/// `.jobs` holds label packets and `.culled` cuts set aside. So are the folders of
/// regions no longer read ([`Region::RETIRED`]).
pub fn cuts_in(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
            let skip = path.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                n.starts_with('.') || Region::RETIRED.contains(&n.as_ref())
            });
            if path.is_dir() && !skip {
                walk(&path, out);
            } else if path.extension().is_some_and(|x| x == "png")
                && path.with_extension("json").exists()
            {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.sort();
    out
}

/// A recording's frames with when each was captured, Unix ms, oldest first: those its
/// `frames.jsonl` lists (`{"t_ms", "file"}`), or without one the files named by their time.
pub fn frames_in(dir: &Path) -> Result<Vec<(u64, PathBuf)>, String> {
    let mut frames: Vec<(u64, PathBuf)> = match std::fs::read_to_string(dir.join("frames.jsonl")) {
        Ok(list) => list
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|l| Some((l["t_ms"].as_u64()?, dir.join(l["file"].as_str()?))))
            .collect(),
        Err(_) => std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .filter_map(|e| {
                let path = e.ok()?.path();
                Some((path.file_stem()?.to_str()?.parse().ok()?, path))
            })
            .collect(),
    };
    frames.sort();
    Ok(frames)
}

/// Every image named, those in a folder in name order.
pub fn images_in(inputs: Vec<PathBuf>) -> Vec<PathBuf> {
    let is_image = |p: &PathBuf| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("png"))
    };
    let mut files = Vec::new();
    for input in inputs {
        let Ok(entries) = std::fs::read_dir(&input) else {
            files.push(input);
            continue;
        };
        let paths = entries.filter_map(|e| e.ok().map(|e| e.path()));
        let mut inside: Vec<PathBuf> = paths.filter(is_image).collect();
        inside.sort();
        files.extend(inside);
    }
    files
}

/// The match a cut came from: the folder above its region's.
pub fn game_of(png: &Path) -> String {
    png.parent()
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

/// The file whose presence in a match's folder holds the whole match out.
pub const HELD_OUT_MARK: &str = ".held-out";

/// A cut's identity: its region and capture time, as `<region>/<t_ms>`. It leaves out the
/// match folder, which a match split can change.
pub fn cut_id(png: &Path) -> String {
    let region = png
        .parent()
        .and_then(Path::file_name)
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let stem = png.file_stem().unwrap_or_default().to_string_lossy();
    format!("{region}/{stem}")
}

/// The cuts out in a round of labelling, by [`cut_id`]: a vote on one is still to come,
/// and it must be there to take it. Its packets are folders in the dataset's `.jobs`, each batch
/// a JSON with the `cuts` it asks about.
pub fn being_labelled(dataset: &Path) -> BTreeSet<String> {
    let files = |dir: &Path| {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        entries.map(|e| e.path()).collect::<Vec<_>>()
    };
    files(&dataset.join(".jobs"))
        .iter()
        .flat_map(|packet| files(packet))
        .filter(|f| f.extension().is_some_and(|x| x == "json"))
        .filter_map(|f| serde_json::from_str::<Value>(&std::fs::read_to_string(f).ok()?).ok())
        .filter_map(|batch| serde_json::from_value::<Vec<PathBuf>>(batch["cuts"].clone()).ok())
        .flatten()
        .map(|cut| cut_id(&cut))
        .collect()
}

/// Whether a cut is held out: its match's folder holds a [`HELD_OUT_MARK`].
pub fn is_held_out(png: &Path) -> bool {
    png.parent()
        .and_then(Path::parent)
        .is_some_and(|game| game.join(HELD_OUT_MARK).exists())
}

/// Moves a cut's `.png` and `.json` to `dest` (its new `.png` path) as a pair. It refuses when
/// either file is missing or either destination exists, and puts the `.png` back when the
/// `.json` fails to follow, so a cut is never split between two folders. The error says what
/// happened, and where each file is when they couldn't be kept together.
pub fn move_cut(png: &Path, dest: &Path) -> Result<(), String> {
    move_cut_with(png, dest, |from, to| std::fs::rename(from, to))
}

fn move_cut_with(
    png: &Path,
    dest: &Path,
    mut rename: impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    let (json, dest_json) = (png.with_extension("json"), dest.with_extension("json"));
    for (from, to) in [(png, dest), (json.as_path(), dest_json.as_path())] {
        if !from.exists() {
            return Err(format!("{} is missing", from.display()));
        }
        if to.exists() {
            return Err(format!("{} already exists", to.display()));
        }
    }
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("making {}: {e}", dir.display()))?;
    }
    rename(png, dest).map_err(|e| format!("moving {}: {e}", png.display()))?;
    if let Err(e) = rename(&json, &dest_json) {
        return Err(match rename(dest, png) {
            Ok(()) => format!("moving {}: {e}; its .png was put back", json.display()),
            Err(back) => format!(
                "moving {}: {e}; putting its .png back failed too ({back}): the cut is split, \
                 its .png at {} and its .json at {}",
                json.display(),
                dest.display(),
                json.display()
            ),
        });
    }
    Ok(())
}

/// One cut's result in a run, as a saved run keeps it by [`cut_id`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutResult {
    /// The label it was scored against: a cut relabelled since is no longer the same case.
    pub expect: Value,
    pub exact: bool,
    pub fields_right: u32,
    pub fields_total: u32,
    /// Whether its match is held out ([`is_held_out`]).
    #[serde(default)]
    pub held_out: bool,
}

/// What changed between two runs, cut by cut.
#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    /// Cut ids read right before and wrong now, under the same label.
    pub broken: Vec<String>,
    /// Cut ids read wrong before and right now, under the same label.
    pub fixed: Vec<String>,
    /// Cuts in both runs under the same label.
    pub matched: usize,
    /// Cuts in both runs whose label changed between them.
    pub relabelled: usize,
    /// Cuts only in the earlier run, or only in this one.
    pub gone: usize,
    pub new: usize,
}

/// Compares two runs' results by cut id.
pub fn changes(
    before: &BTreeMap<String, CutResult>,
    after: &BTreeMap<String, CutResult>,
) -> Changes {
    let mut out = Changes {
        gone: before.keys().filter(|k| !after.contains_key(*k)).count(),
        ..Changes::default()
    };
    for (id, now) in after {
        let Some(was) = before.get(id) else {
            out.new += 1;
            continue;
        };
        if was.expect != now.expect {
            out.relabelled += 1;
            continue;
        }
        out.matched += 1;
        match (was.exact, now.exact) {
            (true, false) => out.broken.push(id.clone()),
            (false, true) => out.fixed.push(id.clone()),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_board_compares_as_a_multiset_of_place_and_star() {
        let want = json!({"units": [
            {"name": "Annie", "star": 2, "place": "board"},
            {"name": null, "star": 1, "place": "bench"},
        ]});
        let same = json!({"units": [
            {"unit_id": null, "star": 1, "place": "bench"},
            {"unit_id": null, "star": 2, "place": "board"},
        ]});
        assert!(compare(Region::Board, &want, &same).exact);
        let off = json!({"units": [{"unit_id": null, "star": 1, "place": "board"}]});
        let c = compare(Region::Board, &want, &off);
        assert_eq!((c.exact, c.fields_right, c.fields_total), (false, 0, 2));
        let none = json!({"units": null});
        assert!(compare(Region::Board, &none, &none).exact);
        assert_eq!(
            label_key(Region::Board, &want),
            label_key(Region::Board, &same)
        );
    }

    #[test]
    fn a_boards_names_are_neither_scored_nor_punished() {
        let want = json!({"units": [{"name": null, "star": 2, "place": "board"}]});
        let named = json!({"units": [{"unit_id": "DA_Jinx19", "star": 2, "place": "board"}]});
        let c = compare(Region::Board, &want, &named);
        assert_eq!((c.exact, c.fields_right, c.fields_total), (true, 1, 1));
    }

    #[test]
    fn a_board_cut_takes_its_round_from_the_stage_cuts_around_it() {
        use RoundKind::*;
        let st = |stage, round| Some(Stage { stage, round });
        let stages = [
            (10_000, None),
            (100_000, st(2, 1)),
            (200_000, st(2, 2)),
            (300_000, st(2, 3)),
            (400_000, st(2, 6)),
            (500_000, st(3, 1)),
        ];
        // Seen within a few seconds, either side.
        assert_eq!(round_at(&stages, 203_000), Pvp);
        assert_eq!(round_at(&stages, 397_000), Pvp);
        // Between 2-2 and 2-3, all PvP; between 2-6 and 3-1, 2-7 is PvE.
        assert_eq!(round_at(&stages, 250_000), Pvp);
        assert_eq!(round_at(&stages, 450_000), Unknown);
        // 2-7 is still on when 3-1 is kept long after it, but not if it may have begun unseen.
        let next = |t| [(100_000, st(2, 7)), (t, st(3, 1))];
        assert_eq!(round_at(&next(150_000), 130_000), Pve);
        assert_eq!(round_at(&next(126_000), 115_000), Unknown);
        // Well before the first 2-1: stage 1. Just before it, or after the last round seen,
        // unknown.
        assert_eq!(round_at(&stages, 40_000), Pve);
        assert_eq!(round_at(&stages, 80_000), Unknown);
        assert_eq!(round_at(&stages, 600_000), Unknown);
        assert_eq!(round_at(&[], 1), Unknown);
    }

    #[test]
    fn other_regions_compare_whole_and_by_field() {
        let want = json!({"xp": {"current": 2, "needed": 20}});
        let got = json!({"xp": {"current": 4, "needed": 20}});
        let c = compare(Region::Xp, &want, &got);
        assert_eq!((c.exact, c.fields_right, c.fields_total), (false, 1, 2));
    }

    #[test]
    fn names_are_scored_apart_from_the_rest_of_the_list() {
        let row = |slot: u32, name: &str, hp: u32, you: bool| json!({"slot": slot, "name": name, "hp": hp, "you": you});
        let want = json!({"players": [row(0, "Ann", 90, false), row(1, "", 80, true), row(2, "Bo", 70, false)]});
        let got = json!({"players": [row(0, "Anm", 90, false), row(1, "", 80, true), row(2, "Bo", 7, false)]});
        let s = scores(Region::Players, &want, &got);
        assert_eq!(
            s.iter().map(|(r, _)| *r).collect::<Vec<_>>(),
            ["players", NAMES]
        );
        // One HP wrong of three rows' slot, HP and whose; one name wrong of two.
        assert_eq!(
            (s[0].1.exact, s[0].1.fields_right, s[0].1.fields_total),
            (false, 8, 9)
        );
        assert_eq!(
            (s[1].1.exact, s[1].1.fields_right, s[1].1.fields_total),
            (false, 1, 2)
        );
        // A row missed counts against both, and shifts no other row.
        let missed = json!({"players": [row(0, "Ann", 90, false), row(1, "", 80, true)]});
        let s = scores(Region::Players, &want, &missed);
        assert_eq!((s[0].1.fields_right, s[1].1.fields_right), (6, 1));
        // No list, no names.
        let none = json!({"players": null});
        assert_eq!(scores(Region::Players, &none, &none).len(), 1);
        assert_eq!(
            scores(Region::Gold, &json!({"gold": 1}), &json!({"gold": 1})).len(),
            1
        );
    }

    #[test]
    fn a_marked_match_is_held_out_whole() {
        let (dir, png) = scratch("held");
        assert!(!is_held_out(&png));
        std::fs::write(dir.join("g").join(HELD_OUT_MARK), b"").unwrap();
        assert!(is_held_out(&png));
        assert!(is_held_out(&dir.join("g/timer/2.png")));
        assert!(!is_held_out(&dir.join("other/gold/1.png")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_retired_regions_folder_is_skipped() {
        let (dir, png) = scratch("retired");
        let old = dir.join("g").join("odds");
        std::fs::create_dir_all(&old).unwrap();
        for ext in ["png", "json"] {
            std::fs::write(old.join("1").with_extension(ext), "").unwrap();
        }
        assert_eq!(cuts_in(&dir), [png]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A fresh folder with a cut in it, `<dir>/g/gold/1.png` and `.json`.
    fn scratch(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "buddy-bench-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let png = dir.join("g/gold/1.png");
        std::fs::create_dir_all(png.parent().unwrap()).unwrap();
        std::fs::write(&png, b"png").unwrap();
        std::fs::write(png.with_extension("json"), b"{}").unwrap();
        (dir, png)
    }

    #[test]
    fn cuts_out_to_be_labelled_are_known_by_id() {
        let (dir, png) = scratch("jobs");
        assert!(being_labelled(&dir).is_empty(), "no packets");
        let packet = dir.join(".jobs/round-1");
        std::fs::create_dir_all(&packet).unwrap();
        let write = |file: PathBuf, text: String| std::fs::write(file, text).unwrap();
        // As the labelling tool writes them: the cuts by their JSON.
        let batch = json!({
            "seat": "one", "region": "gold",
            "cuts": [png.with_extension("json"), dir.join("g/timer/2.json")],
        });
        write(packet.join("01.json"), batch.to_string());
        let other = json!({ "cuts": [dir.join("h/stage/3.json")] });
        write(packet.join("02.json"), other.to_string());
        // Neither a batch: the round's seats, a batch cut short, its instructions.
        let seats = json!({ "seats": ["one"] });
        write(dir.join(".jobs/roster.json"), seats.to_string());
        write(packet.join("03.json"), r#"{"cuts": ["g/xp/4.js"#.into());
        write(packet.join("01.md"), "Read these".into());
        let ids = ["gold/1", "stage/3", "timer/2"].map(String::from);
        assert_eq!(being_labelled(&dir), BTreeSet::from(ids));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_cut_moves_as_a_pair() {
        let (dir, png) = scratch("pair");
        let dest = dir.join(".culled/g/gold/1.png");
        move_cut(&png, &dest).unwrap();
        assert!(!png.exists() && !png.with_extension("json").exists());
        assert!(dest.exists() && dest.with_extension("json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_cut_whose_json_has_a_file_in_the_way_does_not_move() {
        let (dir, png) = scratch("blocked");
        let dest = dir.join(".culled/g/gold/1.png");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(dest.with_extension("json"), b"other").unwrap();
        assert!(move_cut(&png, &dest).is_err());
        assert!(png.exists() && png.with_extension("json").exists());
        assert!(!dest.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_png_moved_without_its_json_goes_back() {
        let (dir, png) = scratch("rollback");
        let dest = dir.join(".culled/g/gold/1.png");
        let mut calls = 0;
        let err = move_cut_with(&png, &dest, |from, to| {
            calls += 1;
            if calls == 2 {
                return Err(std::io::Error::other("locked"));
            }
            std::fs::rename(from, to)
        })
        .unwrap_err();
        assert!(err.contains("put back"), "{err}");
        assert!(png.exists() && png.with_extension("json").exists());
        assert!(!dest.exists());

        // When even the way back fails, the error says where each file is.
        let mut calls = 0;
        let err = move_cut_with(&png, &dest, |from, to| {
            calls += 1;
            if calls >= 2 {
                return Err(std::io::Error::other("locked"));
            }
            std::fs::rename(from, to)
        })
        .unwrap_err();
        assert!(err.contains("split"), "{err}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn changes_list_matched_cuts_that_broke_or_were_fixed() {
        let r = |expect: Value, exact: bool| CutResult {
            expect,
            exact,
            fields_right: u32::from(exact),
            fields_total: 1,
            held_out: false,
        };
        let before = BTreeMap::from([
            ("gold/1".to_string(), r(json!({"gold": 1}), true)),
            ("gold/2".to_string(), r(json!({"gold": 2}), false)),
            ("gold/3".to_string(), r(json!({"gold": 3}), true)),
            ("gold/4".to_string(), r(json!({"gold": 4}), true)),
            ("gold/5".to_string(), r(json!({"gold": 5}), true)),
        ]);
        let after = BTreeMap::from([
            ("gold/1".to_string(), r(json!({"gold": 1}), false)),
            ("gold/2".to_string(), r(json!({"gold": 2}), true)),
            ("gold/3".to_string(), r(json!({"gold": 3}), true)),
            // Relabelled: not the same case any more.
            ("gold/4".to_string(), r(json!({"gold": 40}), false)),
            ("gold/6".to_string(), r(json!({"gold": 6}), true)),
        ]);
        let c = changes(&before, &after);
        assert_eq!(c.broken, vec!["gold/1".to_string()]);
        assert_eq!(c.fixed, vec!["gold/2".to_string()]);
        assert_eq!(
            (c.matched, c.relabelled, c.gone, c.new),
            (3, 1, 1, 1),
            "{c:?}"
        );
    }
}
