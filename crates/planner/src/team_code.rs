//! The game's Team Planner codes, in and out (docs/team-codes.md has the format): `"02"`, ten
//! 3-hex-digit slots of [`buddy_set::CatalogUnit::planner_id`]s, and the set's name (`"TFTSet19"`).
//! A code holds champions only, no hexes.

use buddy_set::Catalog;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::edit::{EditError, EditErrorCode};

/// The most champions a code holds.
pub const CODE_SLOTS: usize = 10;

/// The active plan as a team code: its units in plan order, each once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TeamCodeExport {
    /// Always version `02`, lowercase hex, and the catalog's set name, never `None`.
    Ok { code: String },
    /// No code: never drop a unit silently.
    Refused {
        reason: ExportRefusal,
        /// For `no_id`: the unit ids without a planner id, in plan order. Empty otherwise.
        missing: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ExportRefusal {
    /// The plan has no units.
    Empty,
    /// More than [`CODE_SLOTS`] distinct units.
    TooMany,
    /// Some unit has no planner id. Checked before the other two.
    NoId,
}

/// How an import went, when it made a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ImportReport {
    /// The units the new plan got, in slot order: at least one.
    pub added: Vec<String>,
    /// Planner ids in the code that no catalog unit has, in slot order: skipped, and the UI
    /// says so ("1 unknown skipped").
    pub unknown_ids: Vec<u16>,
    /// The set name the code carried: the catalog's (`"TFTSet19"`) or `"None"` (a PBE client).
    pub set: String,
}

/// What the PBE client writes in place of the set name. Read as the catalog's set, never written.
const PBE_SET: &str = "None";

/// The largest planner id a 3-hex-digit slot holds.
const MAX_ID: u16 = 0xfff;

/// A code found in text, before it is read against a catalog.
struct TeamCode<'a> {
    /// In version 01's format, with 2-digit slots: read only to say which set it's from.
    old: bool,
    /// Planner ids in slot order, each once, without the empty slots.
    ids: Vec<u16>,
    /// `"TFTSet19"`, maybe with `_word` parts after it, or [`PBE_SET`].
    set: &'a str,
}

impl TeamCode<'_> {
    /// The first code in the text with no letter or digit glued to it. A current one anywhere
    /// wins over an old one.
    fn find(text: &str) -> Option<TeamCode<'_>> {
        [("02", 3), ("01", 2)].iter().find_map(|&(version, width)| {
            text.match_indices(version).find_map(|(at, _)| {
                if text[..at].ends_with(|c: char| c.is_ascii_alphanumeric()) {
                    return None;
                }
                let rest = &text[at + version.len()..];
                let (slots, rest) = rest.split_at_checked(width * CODE_SLOTS)?;
                if !slots.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return None;
                }
                let mut ids = Vec::new();
                for slot in 0..CODE_SLOTS {
                    let id = u16::from_str_radix(&slots[slot * width..][..width], 16).ok()?;
                    if id != 0 && !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                let (old, set) = (version == "01", set_name(rest)?);
                Some(TeamCode { old, ids, set })
            })
        })
    }
}

/// The set name the text starts with: `TFTSet19` and any `_word` parts after it, or [`PBE_SET`].
fn set_name(text: &str) -> Option<&str> {
    let end = text.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
    let mut words = text[..end.unwrap_or(text.len())].split('_');
    let set = words.next()?;
    if set == PBE_SET {
        return Some(set);
    }
    let number = set.strip_prefix("TFTSet")?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let parts = words.take_while(|word| !word.is_empty());
    Some(&text[..set.len() + parts.map(|word| 1 + word.len()).sum::<usize>()])
}

/// The code for these units, each once in the order they come, or why there is none.
pub fn export<'a>(
    catalog: &Catalog,
    unit_ids: impl IntoIterator<Item = &'a str>,
) -> TeamCodeExport {
    let mut unique: Vec<&str> = Vec::new();
    for id in unit_ids {
        if !unique.contains(&id) {
            unique.push(id);
        }
    }
    let (mut slots, mut missing) = (String::new(), Vec::new());
    for &id in &unique {
        match catalog.unit(id).and_then(|unit| unit.planner_id) {
            Some(planner_id @ 1..=MAX_ID) => slots += &format!("{planner_id:03x}"),
            _ => missing.push(id.to_owned()),
        }
    }
    let reason = match unique.len() {
        _ if !missing.is_empty() => ExportRefusal::NoId,
        0 => ExportRefusal::Empty,
        1..=CODE_SLOTS => {
            let code = format!("02{slots:0<30}{}", catalog.set_name());
            return TeamCodeExport::Ok { code };
        }
        _ => ExportRefusal::TooMany,
    };
    TeamCodeExport::Refused { reason, missing }
}

/// Reads pasted text against the catalog, or says why nothing in it can load.
pub fn import(catalog: &Catalog, text: &str) -> Result<ImportReport, EditError> {
    let code = TeamCode::find(text)
        .filter(|code| !code.ids.is_empty())
        .ok_or_else(|| {
            let message = "No team code found in the pasted text";
            EditError::new(EditErrorCode::NotACode, message)
        })?;
    if code.old || (code.set != catalog.set_name() && code.set != PBE_SET) {
        let set = code.set.strip_prefix("TFTSet").unwrap_or(code.set);
        let set = set.split('_').next().unwrap_or(set);
        let old = if code.old {
            " (an old code format)"
        } else {
            ""
        };
        return Err(EditError::new(
            EditErrorCode::OtherSet,
            format!("This code is for Set {set}{old}, not Set {}", catalog.set),
        ));
    }
    let mut added = Vec::new();
    let mut unknown_ids = Vec::new();
    for id in code.ids {
        match catalog.unit_by_planner_id(id) {
            Some(u) => added.push(u.id.clone()),
            None => unknown_ids.push(id),
        }
    }
    if added.is_empty() {
        return Err(EditError::new(
            EditErrorCode::NoKnownUnits,
            format!("No champion in this code is in Set {}", catalog.set),
        ));
    }
    Ok(ImportReport {
        added,
        unknown_ids,
        set: code.set.to_owned(),
    })
}
