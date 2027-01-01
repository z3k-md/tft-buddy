//! A run's results as they're saved, and what changed between two.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One cut's result in a run, as a saved run keeps it by [`cut_id`](crate::dataset::cut_id).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutResult {
    /// The label it was scored against: a cut relabelled since is no longer the same case.
    pub expect: Value,
    pub exact: bool,
    pub fields_right: u32,
    pub fields_total: u32,
    /// Whether its match is held out ([`is_held_out`](crate::dataset::is_held_out)).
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
