//! The game's Team Planner codes, in and out (docs/team-codes.md has the format): `"02"` + ten
//! 3-hex-digit slots of [`buddy_set::CatalogUnit::planner_id`]s + the set name (`"TFTSet19"`). A code
//! holds champions only, no hexes. [`decode`] and [`encode`] read and write the text; [`import`] and
//! [`export`] do it against the catalog. Paste and copy go through the clipboard only.
//!
//! - **Import** is [`crate::PlanEdit::Import`]: the pasted text, in which Rust finds the code.
//!   It refuses a code for another set ([`crate::EditErrorCode::OtherSet`]) or with no unit the
//!   catalog knows; otherwise it makes a plan of the known units in slot order (each once,
//!   auto-placed) and reports the rest in an [`ImportReport`].
//! - **Export** is [`crate::PlanState::team_codes`]: each open plan's code, or why it has none,
//!   recomputed with every state so "Copy team code" never waits.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::edit::{EditError, EditErrorCode};
use crate::plan::Plan;
use buddy_set::Catalog;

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

/// What the PBE client writes in place of the set name. Accepted on import as the catalog's
/// set, never written.
pub const PBE_SET: &str = "None";

/// The largest planner id a 3-hex-digit slot holds.
const MAX_ID: u16 = 0xfff;

/// A code found in text, before it is read against a catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamCode {
    /// 2 for current sets; 1 for old sets (2-hex-digit slots), decoded only to refuse them.
    pub version: u8,
    /// `"TFTSet19"` (possibly with `_word` parts after it), or `"None"` from a PBE client.
    pub set: String,
    /// Planner ids in slot order; empty slots and repeats dropped. Never empty.
    pub ids: Vec<u16>,
}

/// Finds and reads a code anywhere in pasted text ("Team code: 02…TFTSet19"): `02` (or `01`) +
/// ten slots of 3 (or 2) hex digits + `TFTSet<n>` with optional `_word` parts, or `None`, with
/// no letter or digit glued on either side. A version 02 code anywhere wins over a 01 code.
/// `None` when there is no code, or every slot is empty.
pub fn decode(text: &str) -> Option<TeamCode> {
    let bytes = text.as_bytes();
    for (version, width) in [(2u8, 3usize), (1, 2)] {
        let Some((slots, set)) = find(bytes, version, width) else {
            continue;
        };
        let mut ids = Vec::new();
        for slot in slots.chunks(width) {
            // `find` checked every byte is an ASCII hex digit.
            let digits = std::str::from_utf8(slot).ok()?;
            let id = u16::from_str_radix(digits, 16).ok()?;
            if id != 0 && !ids.contains(&id) {
                ids.push(id);
            }
        }
        return (!ids.is_empty()).then_some(TeamCode {
            version,
            set: set.to_owned(),
            ids,
        });
    }
    None
}

/// The leftmost code of `version` in `text`: its slot digits and its set name.
fn find(text: &[u8], version: u8, width: usize) -> Option<(&[u8], &str)> {
    let head = [b'0', b'0' + version];
    let digits = width * CODE_SLOTS;
    (0..text.len()).find_map(|i| {
        if i > 0 && text[i - 1].is_ascii_alphanumeric() {
            return None;
        }
        let rest = &text[i..];
        if !rest.starts_with(&head) || rest.len() < 2 + digits {
            return None;
        }
        let slots = &rest[2..2 + digits];
        if !slots.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        let tail = &rest[2 + digits..];
        let len = suffix_len(tail)?;
        // The suffix is ASCII, so this can't split a character.
        let set = std::str::from_utf8(&tail[..len]).ok()?;
        Some((slots, set))
    })
}

/// The length of the set name at the start of `s` (`TFTSet\d+(_[A-Za-z0-9]+)*` or `None`), when
/// no letter or digit follows it.
fn suffix_len(s: &[u8]) -> Option<usize> {
    let end = if s.starts_with(b"TFTSet") {
        let mut k = 6;
        while s.get(k).is_some_and(u8::is_ascii_digit) {
            k += 1;
        }
        if k == 6 {
            return None;
        }
        while s.get(k) == Some(&b'_') && s.get(k + 1).is_some_and(u8::is_ascii_alphanumeric) {
            k += 1;
            while s.get(k).is_some_and(u8::is_ascii_alphanumeric) {
                k += 1;
            }
        }
        k
    } else if s.starts_with(PBE_SET.as_bytes()) {
        PBE_SET.len()
    } else {
        return None;
    };
    (!s.get(end).is_some_and(u8::is_ascii_alphanumeric)).then_some(end)
}

/// Whether `set` is a set name a code may carry.
fn valid_set(set: &str) -> bool {
    set == PBE_SET || suffix_len(set.as_bytes()) == Some(set.len())
}

/// Writes a version 02 code: lowercase hex, filled slots first. Repeats count once. `None` when
/// there are no ids, more than [`CODE_SLOTS`] distinct ones, an id outside `1..=0xfff`, or a
/// set name a code can't carry.
pub fn encode(ids: &[u16], set: &str) -> Option<String> {
    let mut unique: Vec<u16> = Vec::new();
    for &id in ids {
        if !(1..=MAX_ID).contains(&id) {
            return None;
        }
        if !unique.contains(&id) {
            unique.push(id);
        }
    }
    if unique.is_empty() || unique.len() > CODE_SLOTS || !valid_set(set) {
        return None;
    }
    let slots: String = unique.iter().map(|id| format!("{id:03x}")).collect();
    Some(format!("02{slots:0<30}{set}"))
}

/// The code for these unit ids (plan order, repeats allowed) in the catalog's set, or why there
/// is none: [`ExportRefusal::NoId`] (checked first) lists, in order, each distinct id the catalog
/// doesn't know or has no planner id for.
pub fn export_units<'a>(
    catalog: &Catalog,
    unit_ids: impl IntoIterator<Item = &'a str>,
) -> TeamCodeExport {
    let mut unique: Vec<&str> = Vec::new();
    for id in unit_ids {
        if !unique.contains(&id) {
            unique.push(id);
        }
    }
    let mut ids = Vec::with_capacity(unique.len());
    let mut missing = Vec::new();
    for &u in &unique {
        match catalog.unit(u).and_then(|cu| cu.planner_id) {
            Some(id) => ids.push(id),
            None => missing.push(u.to_owned()),
        }
    }
    let refused = |reason, missing| TeamCodeExport::Refused { reason, missing };
    if !missing.is_empty() {
        return refused(ExportRefusal::NoId, missing);
    }
    if ids.is_empty() {
        return refused(ExportRefusal::Empty, Vec::new());
    }
    if ids.len() > CODE_SLOTS {
        return refused(ExportRefusal::TooMany, Vec::new());
    }
    match encode(&ids, &catalog.set_name()) {
        Some(code) => TeamCodeExport::Ok { code },
        // Only an out-of-range planner id gets here.
        None => refused(
            ExportRefusal::NoId,
            unique.iter().map(|&u| u.to_owned()).collect(),
        ),
    }
}

/// A plan's entry in [`PlanState::team_codes`](crate::PlanState::team_codes).
pub fn export(catalog: &Catalog, plan: &Plan) -> TeamCodeExport {
    export_units(catalog, plan.units.iter().map(|u| u.unit_id.as_str()))
}

/// Reads pasted text against the catalog, as [`crate::PlanEdit::Import`] does: the units to
/// add in slot order (each once), the ids skipped, and the set name; or why nothing can load
/// ([`EditErrorCode::NotACode`], [`EditErrorCode::OtherSet`],
/// [`EditErrorCode::NoKnownUnits`]).
pub fn import(catalog: &Catalog, text: &str) -> Result<ImportReport, EditError> {
    let Some(code) = decode(text) else {
        return Err(EditError::new(
            EditErrorCode::NotACode,
            "No team code found in the pasted text",
        ));
    };
    let ours = catalog.set_name();
    if code.version != 2 || (code.set != ours && code.set != PBE_SET) {
        let set = code
            .set
            .strip_prefix("TFTSet")
            .map(|s| s.split('_').next().unwrap_or(s))
            .unwrap_or(&code.set);
        let old = if code.version == 2 {
            ""
        } else {
            " (an old code format)"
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
        set: code.set,
    })
}
