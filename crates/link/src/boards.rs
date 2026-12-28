//! The ranked boards Explorer runs on, kept on this machine: the files the stats pack names
//! (`GET /api/boards/<name>`), read into memory and queried here ([`Boards::explore`]), so what the
//! player selects never leaves the app and Explorer works offline.
//!
//! The server's `src/analysis/boardFiles.ts` writes the files and describes their layout. A file never
//! changes under its name, so [`BoardStore::sync`] fetches only the ones that are new.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::client::{Client, LinkError};
use crate::files::write_atomic;
use crate::stats::ExplorerFiles;

/// In the comps column: a board on no known comp.
pub(crate) const NO_COMP: u8 = 255;

/// Every listed board, in flat columns. A board's unit copies, and all their items, are runs that
/// follow the last board's.
#[derive(Debug, Default)]
pub struct Boards {
    pub(crate) units: Vec<String>,
    pub(crate) items: Vec<String>,
    pub(crate) comps: Vec<CompName>,
    // Per board.
    pub(crate) place: Vec<u8>,
    pub(crate) level: Vec<u8>,
    pub(crate) comp: Vec<u8>,
    /// Where its copies end in `unit`.
    pub(crate) unit_end: Vec<u32>,
    /// Where its items end in `item`.
    pub(crate) item_end: Vec<u32>,
    // Per unit copy.
    pub(crate) unit: Vec<u8>,
    pub(crate) held: Vec<u8>,
    // Per held item.
    pub(crate) item: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CompName {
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

impl Boards {
    pub fn len(&self) -> usize {
        self.place.len()
    }

    pub fn is_empty(&self) -> bool {
        self.place.is_empty()
    }

    /// Adds a boards file's boards after the ones already here.
    fn push_file(&mut self, bytes: &[u8]) -> Result<(), String> {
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

    fn set_comps(&mut self, bytes: &[u8]) -> Result<(), String> {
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
fn number(all: &mut Vec<String>, id: String) -> usize {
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

/// The board files on disk, in a folder of their own.
pub struct BoardStore {
    dir: PathBuf,
}

impl BoardStore {
    /// The folder's name inside the app's cache directory.
    pub const DIR: &str = "boards";

    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The listed files from disk alone; `None` when one is missing or can't be read.
    pub fn load(&self, files: &ExplorerFiles) -> Option<Boards> {
        self.read(files, |_, path| Ok(std::fs::read(path)?))
            .inspect_err(|e| log::info!("ranked boards: not all on disk ({e})"))
            .ok()
    }

    /// The listed files, fetching the ones not on disk yet. Files no longer listed are deleted once
    /// all the listed ones are here.
    pub fn sync(&self, client: &Client, files: &ExplorerFiles) -> Result<Boards, LinkError> {
        let boards = self.read(files, |name, path| match std::fs::read(path) {
            Ok(bytes) => Ok(bytes),
            // A first sync is dozens of requests: one dropped connection shouldn't end it.
            Err(_) => match client.board_file(name) {
                Err(LinkError::Unreachable { .. }) => client.board_file(name),
                answer => answer,
            },
        })?;
        self.keep_only(files);
        Ok(boards)
    }

    fn read(
        &self,
        files: &ExplorerFiles,
        get: impl Fn(&str, &Path) -> Result<Vec<u8>, LinkError>,
    ) -> Result<Boards, LinkError> {
        let mut boards = Boards::default();
        for name in files.boards.iter().chain([&files.comps]) {
            // The name comes from the server and becomes a path here.
            if !is_file_name(name) {
                return Err(LinkError::Decode(format!(
                    "{name:?} isn't a board file's name"
                )));
            }
            let path = self.dir.join(name);
            let bytes = get(name, &path)?;
            let read = if *name == files.comps {
                boards.set_comps(&bytes)
            } else {
                boards.push_file(&bytes)
            };
            if let Err(problem) = read {
                // A damaged copy would fail every time: the next sync fetches it again.
                let _ = std::fs::remove_file(&path);
                return Err(LinkError::Decode(format!("{name}: {problem}")));
            }
            if !path.exists()
                && let Err(e) = write_atomic(&path, &bytes)
            {
                log::warn!("ranked boards {}: couldn't write: {e}", path.display());
            }
        }
        Ok(boards)
    }

    fn keep_only(&self, files: &ExplorerFiles) {
        let listed: HashSet<&str> = files
            .boards
            .iter()
            .chain([&files.comps])
            .map(String::as_str)
            .collect();
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name
                .to_str()
                .is_some_and(|n| is_file_name(n) && !listed.contains(n))
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

fn is_file_name(name: &str) -> bool {
    name.len() <= 128
        && name.strip_suffix(".bin").is_some_and(|stem| {
            !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

#[cfg(test)]
impl Boards {
    /// Adds `n` boards of a comp, placed `places` in turn, fielding units with their items.
    pub(crate) fn add(
        &mut self,
        n: usize,
        comp: &str,
        level: u8,
        places: &[u8],
        units: &[(&str, &[&str])],
    ) {
        let at = self.comps.iter().position(|c| c.key == comp);
        let comp = at.unwrap_or_else(|| {
            let (key, name) = (comp.to_owned(), comp.to_owned());
            self.comps.push(CompName { key, name });
            self.comps.len() - 1
        });
        for &place in places.iter().cycle().take(n) {
            for &(unit, items) in units {
                self.unit
                    .push(number(&mut self.units, unit.to_owned()) as u8);
                self.held.push(items.len() as u8);
                for &item in items {
                    self.item
                        .push(number(&mut self.items, item.to_owned()) as u8);
                }
            }
            self.unit_end.push(self.unit.len() as u32);
            self.item_end.push(self.item.len() as u32);
            self.comp.push(comp as u8);
            self.level.push(level);
            self.place.push(place);
        }
    }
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

    #[test]
    fn only_plain_names_become_paths() {
        assert!(is_file_name("boards-12-19bqliiaroo0m.bin"));
        for bad in [
            "",
            ".bin",
            "../x.bin",
            "a/b.bin",
            "a\\b.bin",
            "C:x.bin",
            "x.bin.exe",
            "x",
        ] {
            assert!(!is_file_name(bad), "{bad:?}");
        }
    }
}
