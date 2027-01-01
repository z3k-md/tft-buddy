//! The board files' format, as the server's `src/analysis/boardFiles.ts` writes and describes it.

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::items::THIEFS_GLOVES;
use super::numbers::{CompNo, ItemNo, UnitNo};
use crate::sample::Sample;

/// In the comps column: a board on no known comp.
const NO_COMP: u8 = 255;

/// The files' boards one after the other, in flat columns. A board's unit copies, and all their
/// items, are runs that follow the last board's. Thief's Gloves stand alone on their holder, without
/// the items they made up.
#[derive(Debug, Clone, Default)]
pub(super) struct Columns {
    /// Ids by number.
    pub units: Vec<String>,
    pub items: Vec<String>,
    pub comps: Vec<CompName>,
    // Per board.
    pub place: Vec<u8>,
    pub level: Vec<u8>,
    /// `None` on no known comp, and until [`Self::set_comps`].
    pub comp: Vec<Option<CompNo>>,
    /// Where its copies end in `unit`.
    pub unit_end: Vec<u32>,
    /// Where its items end in `item`.
    pub item_end: Vec<u32>,
    // Per unit copy.
    pub unit: Vec<UnitNo>,
    pub star: Vec<u8>,
    pub held: Vec<u8>,
    // Per held item.
    pub item: Vec<ItemNo>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct CompName {
    pub key: String,
    pub name: String,
}

#[derive(Deserialize)]
struct BoardsHeader {
    units: Vec<String>,
    items: Vec<String>,
    boards: usize,
    copies: usize,
    held: usize,
}

#[derive(Deserialize)]
struct CompsHeader {
    comps: Vec<CompName>,
    boards: usize,
}

#[derive(Deserialize)]
struct SamplesHeader {
    /// Lowest first.
    ranks: Vec<String>,
    regions: Vec<String>,
    /// The ranks a lobby can average, lowest first; none from a server that doesn't say.
    #[serde(default)]
    lobbies: Vec<String>,
    boards: usize,
}

impl Columns {
    pub fn len(&self) -> usize {
        self.place.len()
    }

    /// Adds a boards file's boards after the ones already here. A damaged file adds nothing.
    pub fn push_file(&mut self, bytes: &[u8]) -> Result<(), String> {
        let (header, mut rest) = split::<BoardsHeader>(bytes)?;
        let mut column = |n: usize| {
            let (column, after) = rest.split_at_checked(n).ok_or("it is cut short")?;
            rest = after;
            Ok::<_, String>(column)
        };
        let results = column(header.boards)?;
        let counts = column(header.boards)?;
        let units = column(header.copies)?;
        let copies = column(header.copies)?;
        let mut items = column(header.held)?;
        if !rest.is_empty() {
            return Err("it is longer than its header says".into());
        }
        let sum = |column: &[u8], of: fn(u8) -> u8| {
            column.iter().map(|&v| usize::from(of(v))).sum::<usize>()
        };
        if sum(counts, |n| n) != units.len() || sum(copies, |c| c >> 4) != items.len() {
            return Err("its counts don't add up".into());
        }
        let past =
            |column: &[u8], ids: &[String]| column.iter().any(|&n| usize::from(n) >= ids.len());
        if past(units, &header.units) || past(items, &header.items) {
            return Err("it points past its ids".into());
        }

        let is_gloves = |id: &String| THIEFS_GLOVES.contains(&id.as_str());
        let is_gloves: Vec<bool> = header.items.iter().map(is_gloves).collect();
        // Each file numbers its own ids.
        let (all_units, unit_no) = joined(&self.units, header.units)?;
        let (all_items, item_no) = joined(&self.items, header.items)?;
        let too_many = |here: usize, more: usize| u32::try_from(here + more).is_err();
        if too_many(self.unit.len(), units.len()) || too_many(self.item.len(), items.len()) {
            return Err("too many boards".into());
        }
        (self.units, self.items) = (all_units, all_items);
        let mut copies = units.iter().zip(copies);
        for (&result, &count) in results.iter().zip(counts) {
            self.place.push((result & 7) + 1);
            self.level.push(result >> 3);
            self.comp.push(None);
            for (&unit, copy) in copies.by_ref().take(usize::from(count)) {
                let (mut on, after) = items.split_at(usize::from(copy >> 4));
                items = after;
                if let Some(at) = on.iter().position(|&i| is_gloves[usize::from(i)]) {
                    on = &on[at..=at];
                }
                self.unit.push(UnitNo(unit_no[usize::from(unit)]));
                // One on the board has a star.
                self.star.push((copy & 15).max(1));
                self.held.push(on.len() as u8);
                let on = on.iter().map(|&i| ItemNo(item_no[usize::from(i)]));
                self.item.extend(on);
            }
            self.unit_end.push(self.unit.len() as u32);
            self.item_end.push(self.item.len() as u32);
        }
        Ok(())
    }

    pub fn set_comps(&mut self, bytes: &[u8]) -> Result<(), String> {
        let (header, column) = split::<CompsHeader>(bytes)?;
        if header.boards != self.len() || column.len() != self.len() {
            return Err(format!(
                "it covers {} boards, not {}",
                column.len(),
                self.len()
            ));
        }
        let past = |&c: &u8| c != NO_COMP && usize::from(c) >= header.comps.len();
        if column.iter().any(past) {
            return Err("it points past its comps".into());
        }
        let comp = |&c: &u8| (c != NO_COMP).then_some(CompNo(c));
        self.comp = column.iter().map(comp).collect();
        self.comps = header.comps;
        Ok(())
    }

    /// The boards in `sample`, by a samples file over the ones here.
    pub fn sampled(&self, bytes: &[u8], sample: &Sample) -> Result<Self, String> {
        let (header, columns) = split::<SamplesHeader>(bytes)?;
        if header.boards != self.len() {
            return Err(format!(
                "it covers {} boards, not {}",
                header.boards,
                self.len()
            ));
        }
        let (players, lobbies) = columns
            .split_at_checked(self.len())
            .ok_or("it is cut short")?;
        let wants_column = if header.lobbies.is_empty() {
            0
        } else {
            self.len()
        };
        if lobbies.len() != wants_column {
            return Err("it isn't as long as its header says".into());
        }
        let ranks = if sample.picks_lobbies() {
            &header.lobbies
        } else {
            &header.ranks
        };
        let lowest = ranks.iter().position(|r| r == sample.rank.id());
        let lowest = lowest.ok_or_else(|| format!("it has no {}", sample.name()))?;
        let regions: Vec<bool> = header
            .regions
            .iter()
            .map(|r| sample.regions.iter().any(|ours| ours.id() == r))
            .collect();
        let past = |&of: &u8| {
            usize::from(of & 15) >= header.ranks.len() || usize::from(of >> 4) >= regions.len()
        };
        if players.iter().any(past)
            || lobbies
                .iter()
                .any(|&l| usize::from(l) >= header.lobbies.len())
        {
            return Err("it points past its ranks or regions".into());
        }
        let rank = |b: usize| {
            if sample.picks_lobbies() {
                lobbies[b]
            } else {
                players[b] & 15
            }
        };
        Ok(self.only(|b| usize::from(rank(b)) >= lowest && regions[usize::from(players[b] >> 4)]))
    }

    /// The boards `wanted` says to keep, by number, in their order.
    fn only(&self, wanted: impl Fn(usize) -> bool) -> Self {
        let mut some = Self {
            units: self.units.clone(),
            items: self.items.clone(),
            comps: self.comps.clone(),
            ..Self::default()
        };
        let (mut units, mut items) = (0, 0);
        for b in 0..self.len() {
            let (unit_end, item_end) = (self.unit_end[b] as usize, self.item_end[b] as usize);
            if wanted(b) {
                some.place.push(self.place[b]);
                some.level.push(self.level[b]);
                some.comp.push(self.comp[b]);
                some.unit.extend_from_slice(&self.unit[units..unit_end]);
                some.star.extend_from_slice(&self.star[units..unit_end]);
                some.held.extend_from_slice(&self.held[units..unit_end]);
                some.item.extend_from_slice(&self.item[items..item_end]);
                // Neither run outgrows the one it came from.
                some.unit_end.push(some.unit.len() as u32);
                some.item_end.push(some.item.len() as u32);
            }
            (units, items) = (unit_end, item_end);
        }
        some
    }
}

fn split<H: DeserializeOwned>(bytes: &[u8]) -> Result<(H, &[u8]), String> {
    let rest = bytes.strip_prefix(b"TFTB").ok_or("it isn't a board file")?;
    let (length, rest) = rest.split_first_chunk::<4>().ok_or("it is cut short")?;
    let length = u32::from_le_bytes(*length) as usize;
    let (header, rest) = rest.split_at_checked(length).ok_or("it is cut short")?;
    let header = serde_json::from_slice(header).map_err(|e| format!("its header: {e}"))?;
    Ok((header, rest))
}

/// The number of `id` in `all`, which learns it when it's new; `None` once all are taken but
/// [`UnitNo::NONE`]'s.
pub(super) fn number(all: &mut Vec<String>, id: String) -> Option<u8> {
    let known = all.iter().position(|known| *known == id);
    let at = known.unwrap_or_else(|| {
        all.push(id);
        all.len() - 1
    });
    u8::try_from(at).ok().filter(|&n| n != u8::MAX)
}

/// `known` with a file's new `ids` after them, and the number there of each of the file's.
fn joined(known: &[String], ids: Vec<String>) -> Result<(Vec<String>, Vec<u8>), String> {
    let mut all = known.to_vec();
    let numbers = ids.into_iter().map(|id| number(&mut all, id));
    let numbers = numbers.collect::<Option<_>>();
    Ok((all, numbers.ok_or("over 255 different ids")?))
}

#[cfg(test)]
mod tests {
    use super::super::testing::catalog;
    use super::super::{Boards, UnitCopy};
    use super::*;
    use crate::sample::{Rank, RankedBy};

    fn file(header: &str, columns: &[u8]) -> Vec<u8> {
        let mut bytes = b"TFTB".to_vec();
        bytes.extend((header.len() as u32).to_le_bytes());
        bytes.extend(header.as_bytes());
        bytes.extend(columns);
        bytes
    }

    const HEADER: &str =
        r#"{"units":["Vi","Jinx"],"items":["Bow"],"boards":1,"copies":2,"held":1}"#;
    /// Third at level 9: Vi with a Bow, then Jinx.
    const COLUMNS: [u8; 7] = [2 | 9 << 3, 2, 0, 1, 1 | 1 << 4, 2, 0];

    #[test]
    fn files_with_their_own_numbering_join_into_one() {
        let mut columns = Columns::default();
        columns.push_file(&file(HEADER, &COLUMNS)).unwrap();
        let other = HEADER.replace(r#""Vi","Jinx""#, r#""Jinx","Zed""#);
        columns.push_file(&file(&other, &COLUMNS)).unwrap();
        let comps = r#"{"comps":[{"key":"k","name":"n"}],"boards":2}"#;
        columns.set_comps(&file(comps, &[NO_COMP, 0])).unwrap();

        let boards = Boards::new(columns, catalog().into());
        let read = boards.all().map(|b| {
            let copies = boards.copies_of(b).map(|UnitCopy { unit, star, items }| {
                let items = items.iter().map(|&i| boards.item_id(i));
                let copy: Vec<&str> = [boards.unit_id(unit)].into_iter().chain(items).collect();
                format!("{star} {}", copy.join(" "))
            });
            let copies = copies.collect::<Vec<_>>().join(", ");
            let comp = boards.comp_of(b).is_some();
            (boards.finish(b).place, boards.level(b), comp, copies)
        });
        assert_eq!(
            read.collect::<Vec<_>>(),
            [
                (3, 9, false, "1 Vi Bow, 2 Jinx".into()),
                (3, 9, true, "1 Jinx Bow, 2 Zed".into())
            ]
        );
    }

    #[test]
    fn thiefs_gloves_stand_alone_whichever_slot_they_are_in() {
        for gloves in THIEFS_GLOVES {
            let header = format!(
                r#"{{"units":["Vi","Jinx"],"items":["Bow","{gloves}"],"boards":1,"copies":2,"held":4}}"#
            );
            let mut columns = Columns::default();
            let board = [2 | 9 << 3, 2, 0, 1, 1 | 3 << 4, 1 | 1 << 4, 0, 1, 0, 0];
            columns.push_file(&file(&header, &board)).unwrap();
            assert_eq!(columns.held, [1, 1]);
            assert_eq!(columns.item, [ItemNo(1), ItemNo(0)]);
            assert_eq!(columns.item_end, [2]);
        }
    }

    #[test]
    fn damaged_files_are_refused() {
        let ok = file(HEADER, &COLUMNS);
        let mut long = ok.clone();
        long.push(0);
        let points_past = file(HEADER, &[2 | 9 << 3, 2, 0, 7, 1 | 1 << 4, 2, 0]);
        let miscounted = file(HEADER, &[2 | 9 << 3, 1, 0, 1, 1 | 1 << 4, 2, 0]);
        for bad in [
            &ok[..ok.len() - 1],
            &ok[..6],
            b"<html>",
            &long,
            &points_past,
            &miscounted,
        ] {
            let mut columns = Columns::default();
            assert!(columns.push_file(bad).is_err());
            assert!(columns.units.is_empty() && columns.place.is_empty());
        }
        let mut b = Columns::default();
        b.push_file(&ok).unwrap();
        let comps = r#"{"comps":[{"key":"k","name":"n"}],"boards":1}"#;
        assert!(b.set_comps(&file(comps, &[1])).is_err());
        assert!(b.set_comps(&file(comps, &[0, 0])).is_err());
        assert!(b.set_comps(&file(comps, &[NO_COMP])).is_ok());
    }

    #[test]
    fn a_file_with_more_ids_than_there_are_numbers_adds_nothing() {
        let mut columns = Columns::default();
        columns.push_file(&file(HEADER, &COLUMNS)).unwrap();
        let before = columns.clone();
        let more: Vec<String> = (0..255).map(|n| format!("item {n}")).collect();
        let header = serde_json::json!({
            "units": ["Zed"], "items": more, "boards": 0, "copies": 0, "held": 0,
        });
        assert!(columns.push_file(&file(&header.to_string(), &[])).is_err());
        assert_eq!((columns.units, columns.items), (before.units, before.items));
    }

    #[test]
    fn a_samples_file_that_knows_no_lobbies_still_has_the_players() {
        let players = r#"{"ranks":["emerald","master"],"regions":["na"],"boards":1}"#;
        let both = players.replace(r#""boards""#, r#""lobbies":["emerald","master"],"boards""#);
        let kept = |header: &str, column: &[u8], by| {
            let mut columns = Columns::default();
            columns.push_file(&file(HEADER, &COLUMNS)).unwrap();
            let sample = Sample {
                by,
                rank: Rank::Master,
                ..Sample::default()
            };
            let sampled = columns.sampled(&file(header, column), &sample);
            sampled.map(|c| c.len()).ok()
        };
        // A Master in an Emerald lobby.
        assert_eq!(kept(players, &[1], RankedBy::Player), Some(1));
        assert_eq!(kept(players, &[1], RankedBy::Lobby), None);
        assert_eq!(kept(&both, &[1, 0], RankedBy::Player), Some(1));
        assert_eq!(kept(&both, &[1, 0], RankedBy::Lobby), Some(0));
        // A column short, one too many, and a lobby past the ranks.
        assert_eq!(kept(&both, &[1], RankedBy::Player), None);
        assert_eq!(kept(players, &[1, 0], RankedBy::Player), None);
        assert_eq!(kept(&both, &[1, 2], RankedBy::Player), None);
    }
}
