//! What every source's states must keep to ([`Checker`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Arguments;

use crate::state::{
    CollabSign, Latest, MatchState, SHOP_SLOTS, ShopSlot, Spot, TraitCount, Unit, Xp,
};

/// Holds a source to the interface: give it each state in turn, and it says what's wrong with it.
/// For tests and replays; a source passes when nothing ever is.
///
/// It can tell that a state makes sense, not that it's right: a wrong champion passes, one that
/// doesn't exist fails.
pub struct Checker {
    /// The set's units, summons, dummies and traits.
    ids: BTreeSet<String>,
    /// The newest that each field was ever known.
    newest: BTreeMap<String, Newest>,
}

/// As of when a field was known, and the id of the state that said so.
struct Newest {
    id: u64,
    as_of_ms: u64,
}

impl Checker {
    /// `ids`: the ids of the set's units, summons, dummies and traits.
    pub fn new(ids: impl IntoIterator<Item = String>) -> Self {
        Self {
            ids: ids.into_iter().collect(),
            newest: BTreeMap::new(),
        }
    }

    /// Takes the next state, and returns everything wrong with it.
    pub fn see(&mut self, state: &MatchState) -> Vec<String> {
        let mut wrong = Vec::new();
        self.values(state, &mut wrong);
        self.times(state, &mut wrong);
        wrong
    }

    /// Each value is one the game could show.
    fn values(&self, state: &MatchState, wrong: &mut Vec<String>) {
        let mut must = |ok: bool, otherwise: Arguments| {
            if !ok {
                wrong.push(otherwise.to_string());
            }
        };
        if let Some(stage) = value(&state.stage) {
            let known = stage.stage >= 1 && stage.round >= 1;
            must(known, format_args!("round {stage}"));
        }
        if let Some(level) = value(&state.level) {
            must((1..=10).contains(level), format_args!("level {level}"));
        }
        if let Some(Xp { current, needed }) = value(&state.xp) {
            must(current < needed, format_args!("XP {current}/{needed}"));
        }
        if let Some(shop) = value(&state.shop) {
            let slots = shop.len();
            must(slots == SHOP_SLOTS, format_args!("{slots} shop slots"));
            for slot in shop {
                let ShopSlot::Card { unit_ids } = slot else {
                    continue;
                };
                for id in unit_ids {
                    must(self.ids.contains(id), format_args!("no unit {id}: shop"));
                }
            }
        }
        for Unit {
            unit_id,
            star,
            spot,
        } in value(&state.units).into_iter().flatten()
        {
            let exists = match *spot {
                Spot::Hex { row, column } => row < 4 && column < 7,
                Spot::Bench(slot) => slot < 9,
            };
            must(exists, format_args!("no spot {spot}"));
            let shown = star.is_none_or(|s| (1..=3).contains(&s));
            must(shown, format_args!("{star:?} stars on {spot}"));
            if let Some(id) = unit_id {
                must(self.ids.contains(id), format_args!("no unit {id}: {spot}"));
            }
        }
        for TraitCount { trait_id: id, .. } in value(&state.traits).into_iter().flatten() {
            must(self.ids.contains(id), format_args!("no trait {id}"));
        }
        for sign in &state.collab {
            let ids = match &sign.value {
                CollabSign::Everyone(ids) => ids.as_slice(),
                CollabSign::Unit { unit_id, .. } => std::slice::from_ref(unit_id),
            };
            for id in ids {
                must(self.ids.contains(id), format_args!("no unit {id}: Collab"));
            }
        }
        let players = || state.players.iter().map(|p| &p.value);
        let places: Vec<u8> = players().map(|p| p.place).collect();
        let in_order =
            places.iter().all(|p| (1..=8).contains(p)) && places.is_sorted_by(|a, b| a < b);
        must(in_order, format_args!("places {places:?}"));
        let once = players().filter(|p| p.you).count() <= 1;
        must(once, format_args!("the player in two places"));
        let others: Vec<u32> = players().filter_map(|p| p.id).collect();
        let once = others.iter().collect::<BTreeSet<_>>().len() == others.len();
        must(
            once,
            format_args!("one of the others in two places: {others:?}"),
        );
    }

    /// Nothing is known as of earlier than it was before, and nothing is kept from what is over.
    fn times(&mut self, state: &MatchState, wrong: &mut Vec<String>) {
        let id = state.id;
        for (field, as_of_ms) in times(state) {
            match self.newest.get(&field) {
                Some(was) if was.id == id && as_of_ms < was.as_of_ms => {
                    let was = was.as_of_ms;
                    wrong.push(format!("{field} went back from {was} to {as_of_ms}"));
                }
                Some(was) if was.id != id && as_of_ms <= was.as_of_ms => {
                    wrong.push(format!("{field} kept from the match before"));
                }
                _ => {
                    self.newest.insert(field, Newest { id, as_of_ms });
                }
            }
        }
    }
}

fn value<T>(field: &Option<Latest<T>>) -> Option<&T> {
    field.as_ref().map(|f| &f.value)
}

/// When each field that has a value was known as of.
fn times(state: &MatchState) -> Vec<(String, u64)> {
    fn at<T>(field: &Option<Latest<T>>) -> Option<u64> {
        field.as_ref().map(|f| f.as_of_ms)
    }
    let fields = [
        ("stage", at(&state.stage)),
        ("timer", at(&state.timer)),
        ("level", at(&state.level)),
        ("xp", at(&state.xp)),
        ("gold", at(&state.gold)),
        ("streak", at(&state.streak)),
        ("shop", at(&state.shop)),
        ("units", at(&state.units)),
        ("traits", at(&state.traits)),
        ("augments", at(&state.augments)),
    ];
    let fields = fields
        .into_iter()
        .filter_map(|(name, t)| Some((name.to_owned(), t?)));
    let players = state.players.iter();
    let players = players.map(|p| (format!("place {}", p.value.place), p.as_of_ms));
    let collab = state.collab.iter().map(|sign| {
        let of = match &sign.value {
            CollabSign::Everyone(_) => "everyone",
            CollabSign::Unit { unit_id, .. } => unit_id,
        };
        (format!("Collab of {of}"), sign.as_of_ms)
    });
    fields.chain(players).chain(collab).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Player, Stage};

    fn as_of<T>(as_of_ms: u64, value: T) -> Option<Latest<T>> {
        Some(Latest { value, as_of_ms })
    }

    fn checker() -> Checker {
        Checker::new(["DA_Jinx19".to_owned()])
    }

    fn units(unit_id: &str, star: u8, spot: Spot) -> MatchState {
        let unit = Unit {
            unit_id: Some(unit_id.into()),
            star: Some(star),
            spot,
        };
        MatchState {
            units: as_of(1, vec![unit]),
            ..MatchState::default()
        }
    }

    fn player(place: u8, you: bool, id: Option<u32>) -> Latest<Player> {
        Latest {
            value: Player {
                place,
                you,
                id,
                name: None,
                hp: Some(100),
            },
            as_of_ms: 1,
        }
    }

    #[test]
    fn a_match_that_moves_on_is_fine() {
        let mut checker = checker();
        assert!(checker.see(&MatchState::default()).is_empty());
        let mut state = units("DA_Jinx19", 2, Spot::Bench(8));
        state.gold = as_of(5, 30);
        state.players = vec![player(1, false, Some(4)), player(3, true, None)];
        assert!(checker.see(&state).is_empty());
        // Held, then seen again, then the next match.
        assert!(checker.see(&state).is_empty());
        state.gold = as_of(9, 30);
        assert!(checker.see(&state).is_empty());
        let next = MatchState {
            id: 1,
            gold: as_of(12, 0),
            ..MatchState::default()
        };
        assert!(checker.see(&next).is_empty());
    }

    #[test]
    fn values_the_game_never_shows_are_wrong() {
        let bench = Spot::Bench(0);
        let wrong = [
            units("DA_Nobody19", 1, bench),
            units("DA_Jinx19", 4, bench),
            units("DA_Jinx19", 1, Spot::Bench(9)),
            units("DA_Jinx19", 1, Spot::Hex { row: 4, column: 0 }),
            MatchState {
                stage: as_of(1, Stage { stage: 0, round: 1 }),
                ..MatchState::default()
            },
            MatchState {
                level: as_of(1, 0),
                ..MatchState::default()
            },
            MatchState {
                xp: as_of(
                    1,
                    Xp {
                        current: 6,
                        needed: 6,
                    },
                ),
                ..MatchState::default()
            },
            MatchState {
                shop: as_of(1, vec![ShopSlot::Empty; 4]),
                ..MatchState::default()
            },
            MatchState {
                players: vec![player(2, false, None), player(1, false, None)],
                ..MatchState::default()
            },
            MatchState {
                players: vec![player(1, true, None), player(2, true, None)],
                ..MatchState::default()
            },
            MatchState {
                players: vec![player(1, false, Some(3)), player(2, false, Some(3))],
                ..MatchState::default()
            },
        ];
        for state in wrong {
            assert_eq!(checker().see(&state).len(), 1, "{state:?}");
        }
    }

    #[test]
    fn time_never_goes_back_and_a_new_match_keeps_nothing() {
        let gold = |id, t| MatchState {
            id,
            gold: as_of(t, 30),
            ..MatchState::default()
        };
        let mut checker = checker();
        assert!(checker.see(&gold(0, 10)).is_empty());
        assert_eq!(checker.see(&gold(0, 9)), ["gold went back from 10 to 9"]);
        assert_eq!(
            checker.see(&gold(1, 9)),
            ["gold kept from the match before"]
        );
    }

    #[test]
    fn a_state_without_a_field_doesnt_make_the_checker_forget_it() {
        let gold = |id, t| MatchState {
            id,
            gold: as_of(t, 30),
            ..MatchState::default()
        };
        let blank = |id| MatchState {
            id,
            ..MatchState::default()
        };
        let mut checker = checker();
        for fine in [gold(0, 10), blank(0)] {
            assert!(checker.see(&fine).is_empty());
        }
        assert_eq!(checker.see(&gold(0, 9)), ["gold went back from 10 to 9"]);
        // A whole match without one, too.
        for blank in [blank(1), blank(2)] {
            assert!(checker.see(&blank).is_empty());
        }
        for t in [9, 10] {
            assert_eq!(
                checker.see(&gold(2, t)),
                ["gold kept from the match before"]
            );
        }
        assert!(checker.see(&gold(2, 11)).is_empty());
    }
}
