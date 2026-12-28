//! The board files' format, as the server's `src/analysis/boardFiles.ts` writes and describes it.

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::{Boards, CompName, NO_COMP};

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

impl Boards {
    /// Adds a boards file's boards after the ones already here.
    pub(super) fn push_file(&mut self, bytes: &[u8]) -> Result<(), String> {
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
        let items = column(header.held)?;
        if !rest.is_empty() {
            return Err("it is longer than its header says".into());
        }
        let sum = |column: &[u8], of: fn(u8) -> u8| {
            column.iter().map(|&v| usize::from(of(v))).sum::<usize>()
        };
        if sum(counts, |n| n) != units.len() || sum(copies, |c| c >> 4) != items.len() {
            return Err("its counts don't add up".into());
        }
        // Each file numbers its own ids.
        let units = renumber(&mut self.units, header.units, units)?;
        let items = renumber(&mut self.items, header.items, items)?;

        let (mut copy, mut item) = (0, 0);
        let (unit_base, item_base) = (self.unit.len(), self.item.len());
        for (&result, &count) in results.iter().zip(counts) {
            self.place.push((result & 7) + 1);
            self.level.push(result >> 3);
            let end = copy + usize::from(count);
            item += sum(&copies[copy..end], |c| c >> 4);
            copy = end;
            self.unit_end.push(offset(unit_base + copy)?);
            self.item_end.push(offset(item_base + item)?);
        }
        self.unit.extend(units);
        self.held.extend(copies.iter().map(|c| c >> 4));
        self.item.extend(items);
        Ok(())
    }

    pub(super) fn set_comps(&mut self, bytes: &[u8]) -> Result<(), String> {
        let (header, column) = split::<CompsHeader>(bytes)?;
        if header.boards != self.len() || column.len() != self.len() {
            return Err(format!(
                "it covers {} boards, not {}",
                column.len(),
                self.len()
            ));
        }
        if column
            .iter()
            .any(|&c| c != NO_COMP && usize::from(c) >= header.comps.len())
        {
            return Err("it points past its comps".into());
        }
        self.comps = header.comps;
        self.comp = column.to_vec();
        Ok(())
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

/// Where `id` is in `all`, which learns it when it's new.
pub(super) fn number(all: &mut Vec<String>, id: String) -> usize {
    all.iter()
        .position(|known| *known == id)
        .unwrap_or_else(|| {
            all.push(id);
            all.len() - 1
        })
}

/// A file's column in the numbering of `all`, which learns the file's new ids.
fn renumber(all: &mut Vec<String>, ids: Vec<String>, column: &[u8]) -> Result<Vec<u8>, String> {
    let mut to = Vec::with_capacity(ids.len());
    for id in ids {
        to.push(u8::try_from(number(all, id)).map_err(|_| "over 256 different ids")?);
    }
    column
        .iter()
        .map(|&v| to.get(usize::from(v)).copied())
        .collect::<Option<_>>()
        .ok_or_else(|| "it points past its ids".into())
}

fn offset(n: usize) -> Result<u32, String> {
    u32::try_from(n).map_err(|_| "too many boards".into())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut b = Boards::default();
        b.push_file(&file(HEADER, &COLUMNS)).unwrap();
        let other = HEADER.replace(r#""Vi","Jinx""#, r#""Jinx","Zed""#);
        b.push_file(&file(&other, &COLUMNS)).unwrap();
        assert_eq!(b.units, ["Vi", "Jinx", "Zed"]);
        assert_eq!((&b.place[..], &b.level[..]), (&[3, 3][..], &[9, 9][..]));
        assert_eq!(b.unit, [0, 1, 1, 2]);
        assert_eq!(
            (&b.unit_end[..], &b.item_end[..]),
            (&[2, 4][..], &[1, 2][..])
        );
        assert_eq!((&b.held[..], &b.item[..]), (&[1, 0, 1, 0][..], &[0, 0][..]));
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
            assert!(Boards::default().push_file(bad).is_err());
        }
        let mut b = Boards::default();
        b.push_file(&ok).unwrap();
        let comps = r#"{"comps":[{"key":"k","name":"n"}],"boards":1}"#;
        assert!(b.set_comps(&file(comps, &[1])).is_err());
        assert!(b.set_comps(&file(comps, &[0, 0])).is_err());
        assert!(b.set_comps(&file(comps, &[NO_COMP])).is_ok());
    }
}
