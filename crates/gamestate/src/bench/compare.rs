//! How a reading is scored against its label.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::cut::Region;

/// How one reading compares with its label: whole, and in fields right out of fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compare {
    pub exact: bool,
    pub fields_right: u32,
    pub fields_total: u32,
}

/// Compares a reading's values with a label of `region`: whole, and field by field. A board's are
/// its units, by place and star. The fields are the label's: one that only the reading has costs it
/// `exact` and no more. That stays so, as old runs' scores are compared with new ones.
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

/// A board's units counted by place and star, or `None` for no planning board. Their order means
/// nothing, and their names aren't scored.
fn board_units(board: &Value) -> Option<BTreeMap<(&str, Option<u64>), u32>> {
    let mut units = BTreeMap::new();
    for unit in board["units"].as_array()? {
        let place = unit["place"].as_str().unwrap_or_default();
        *units.entry((place, unit["star"].as_u64())).or_default() += 1;
    }
    Some(units)
}

/// Its fields are the units matched, out of the larger side's count. That count is never below one,
/// so that no board against no board is one right of one.
fn compare_board(expect: &Value, got: &Value) -> Compare {
    let count = |units: &BTreeMap<_, u32>| units.values().sum::<u32>();
    let (want, have) = (board_units(expect), board_units(got));
    let (fields_right, fields_total) = match (&want, &have) {
        (None, None) => (1, 1),
        (Some(want), Some(have)) => {
            let matched = |(unit, n): (_, &u32)| have.get(unit).map_or(0, |m| *n.min(m));
            let right = want.iter().map(matched).sum();
            (right, count(want).max(count(have)))
        }
        (Some(only), None) | (None, Some(only)) => (0, count(only)),
    };
    Compare {
        exact: want == have,
        fields_right,
        fields_total: fields_total.max(1),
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
}
