//! What a plan read from `plans.json` goes through. An edit is refused when it's wrong, but a saved
//! plan is repaired: it may be from an older version, an earlier patch, or a damaged file.

use crate::board::{Board, tidy_bonus};
use crate::hexes::Occupancy;
use crate::plan::{MAX_COPIES, MAX_NAME_CHARS, NEW_PLAN, PLAN_SCHEMA, Plan};
use buddy_set::Catalog;

/// What [`NEW_PLAN`] was up to 0.1.0, when a number could follow either.
const OLD_NEW_PLAN: &str = "New plan";

/// The units the plans lost, which the player is told of.
#[derive(Debug, Default)]
pub(crate) struct Dropped {
    /// Not in the catalog.
    unknown: usize,
    /// Copies past [`MAX_COPIES`], from before there was a cap.
    extra: usize,
}

impl Dropped {
    pub fn note(&self, set: u32) -> Option<String> {
        let unknown = (self.unknown > 0).then(|| {
            let n = self.unknown;
            let units = if n == 1 { "unit" } else { "units" };
            format!("Dropped {n} {units} not in Set {set} from your plans")
        });
        let extra = (self.extra > 0).then(|| {
            let n = self.extra;
            let copies = if n == 1 { "copy" } else { "copies" };
            format!("Dropped {n} extra {copies}: a plan holds at most {MAX_COPIES} of a champion")
        });
        sentences([unknown, extra])
    }
}

/// The notes there are as one line.
pub(crate) fn sentences(notes: [Option<String>; 2]) -> Option<String> {
    let notes = notes.into_iter().flatten();
    notes.reduce(|a, b| format!("{a}. {b}"))
}

/// Makes a loaded plan one that edits could have made, but for its id. A unit whose hex is off the
/// board or taken is auto-placed.
pub(crate) fn repair(catalog: &Catalog, plan: &mut Plan, dropped: &mut Dropped) {
    plan.schema = PLAN_SCHEMA;
    let saved = Board::of(plan);
    let mut board = Board {
        units: Vec::new(),
        bonus: tidy_bonus(catalog, saved.bonus),
        ..saved
    };
    let mut taken = Occupancy::default();
    for mut unit in saved.units {
        if catalog.unit(&unit.unit_id).is_none() {
            dropped.unknown += 1;
        } else if board.copies(&unit.unit_id) >= MAX_COPIES {
            dropped.extra += 1;
        } else {
            unit.hex = unit.hex.filter(|&hex| taken.take(hex));
            board.units.push(unit);
        }
    }
    board.settle(catalog);
    board.put(plan);

    plan.name = repaired_name(&plan.name);
    if is_default_name(&plan.name, OLD_NEW_PLAN) {
        plan.name = plan.name.replacen(OLD_NEW_PLAN, NEW_PLAN, 1);
    }
    // A blank board an older version numbered is only the next match's.
    if plan.is_empty() && is_default_name(&plan.name, NEW_PLAN) {
        plan.name = NEW_PLAN.to_owned();
        plan.saved = false;
    }
}

fn repaired_name(name: &str) -> String {
    let cut: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    match cut.trim_end() {
        "" => "Plan".to_owned(),
        name => name.to_owned(),
    }
}

/// `name` is `base`, or `base` and a number.
fn is_default_name(name: &str, base: &str) -> bool {
    let Some(rest) = name.strip_prefix(base) else {
        return false;
    };
    let number = rest.strip_prefix(' ').map(str::parse::<u32>);
    rest.is_empty() || matches!(number, Some(Ok(_)))
}
