//! The reader's [`GameState`] as the app's features get it: a [`MatchState`], which says nothing of
//! how it was read. What stays behind is the reader's own business: sight, doubts, raw text, pixels,
//! lanes and scenes.

use buddy_match::{
    Augment, CollabSign, Latest, MatchState, Player, ShopSlot, Spot, TraitCount, Unit,
};
use buddy_planner::SlotKind;

use crate::known::Known;
use crate::set;
use crate::state::{self, CollabSeen, GameState};
use crate::units;

impl GameState {
    /// What's known of the match. Each value is as of the newest cut that showed it.
    pub fn match_state(&self) -> MatchState {
        MatchState {
            id: self.epoch.generation,
            stage: latest(&self.stage, |s| *s),
            timer: latest(&self.timer, |t| *t),
            level: latest(&self.level, |l| *l),
            xp: latest(&self.xp, |xp| *xp),
            gold: latest(&self.gold, |g| *g),
            streak: latest(&self.streak, |s| *s),
            shop: latest(&self.shop, |slots| slots.iter().map(shop_slot).collect()),
            units: latest(&self.board, |board| {
                let instruments = self.instruments.placed().into_iter().map(instrument);
                board.units.iter().map(unit).chain(instruments).collect()
            }),
            traits: latest(&self.traits, |t| t.rows.iter().filter_map(count).collect()),
            augments: latest(&self.augments, |a| a.iter().map(augment).collect()),
            players: (1..)
                .zip(&self.players)
                .filter_map(|(place, row)| latest(row, |p| player(place, p)))
                .collect(),
            collab: collab_signs(&self.collab),
        }
    }
}

fn latest<T, U>(known: &Known<T>, of: impl FnOnce(&T) -> U) -> Option<Latest<U>> {
    let value = of(known.value.as_ref()?);
    Some(Latest {
        value,
        as_of_ms: known.confirmed_ms,
    })
}

fn shop_slot(slot: &state::ShopSlot) -> ShopSlot {
    let card = units::card(slot);
    match card.kind {
        SlotKind::Empty => ShopSlot::Empty,
        _ => ShopSlot::Card {
            unit_ids: card.candidate_ids,
        },
    }
}

fn unit(unit: &state::BoardUnit) -> Unit {
    Unit {
        unit_id: unit.unit_id.clone(),
        star: unit.star,
        spot: unit.spot,
    }
}

fn instrument((id, spot): (&str, Spot)) -> Unit {
    Unit {
        unit_id: Some(id.to_owned()),
        star: None,
        spot,
    }
}

/// The reader names a trait as the set pack spells it.
fn count(row: &state::TraitRow) -> Option<TraitCount> {
    let name = row.name.as_deref()?;
    let listed = set::catalog().traits.iter().find(|t| t.name == name)?;
    Some(TraitCount {
        trait_id: listed.id.clone(),
        count: row.count,
        active: row.active,
    })
}

fn augment(augment: &state::Augment) -> Augment {
    Augment {
        ids: augment.ids.clone(),
        since: augment.since,
    }
}

fn collab_signs(seen: &CollabSeen) -> Vec<Latest<CollabSign>> {
    let everyone = seen.everyone.iter().map(|(ids, as_of_ms)| Latest {
        value: CollabSign::Everyone(ids.clone()),
        as_of_ms: *as_of_ms,
    });
    let units = seen.units.iter().map(|(id, &(has, as_of_ms))| Latest {
        value: CollabSign::Unit {
            unit_id: id.clone(),
            has,
        },
        as_of_ms,
    });
    everyone.chain(units).collect()
}

fn player(place: u8, player: &state::Player) -> Player {
    Player {
        place,
        you: player.you,
        id: player.id,
        // The player's own row shows none.
        name: player.name.clone().filter(|name| !name.is_empty()),
        hp: player.hp,
    }
}

#[cfg(test)]
mod tests {
    use buddy_match::{Checker, Stage};

    use super::*;
    use crate::layout::Px;
    use crate::matches::NewMatch;
    use crate::pipelines::board::instruments::Instrument;
    use crate::pipelines::board::{Phase, RoundKind};
    use crate::state::{BoardRead, BoardUnit, Field, Place, Reading, TraitRow, TraitsRead};

    fn checker() -> Checker {
        let set = set::catalog();
        let units = set.units.iter().map(|u| u.id.clone());
        Checker::new(
            units
                .chain(set.traits.iter().map(|t| t.id.clone()))
                .chain(set.summons.iter().map(|s| s.id.clone())),
        )
    }

    fn stage(stage: u8, round: u8) -> Reading {
        Reading::Stage {
            stage: Some(Field::new("", Some(Stage { stage, round }))),
        }
    }

    fn gold(gold: u32) -> Reading {
        Reading::Gold {
            gold: Some(Field::new("", Some(gold))),
        }
    }

    fn board(t_ms: u64) -> Reading {
        Reading::Board {
            board: Some(BoardRead {
                t_ms,
                enemies: false,
                covered: false,
                dragging: false,
                in_hand: None,
                units: vec![BoardUnit {
                    place: Place::Bench,
                    spot: Spot::Bench(2),
                    star: Some(1),
                    unit_id: None,
                    look: None,
                    bar: Px::default(),
                    body: Px::default(),
                }],
                instruments: Some(vec![Instrument {
                    spot: Spot::Hex { row: 1, column: 2 },
                    band: 0,
                }]),
            }),
            phase: Phase::Planning,
            round: RoundKind::Unknown,
        }
    }

    fn row(slot: usize, name: Option<&str>, you: bool, id: Option<u32>) -> state::Player {
        state::Player {
            slot,
            name: name.map(Into::into),
            hp: Some(100),
            you,
            id,
        }
    }

    #[test]
    fn every_field_the_reader_knows_is_told_with_ids_and_when() {
        let shown = |name: Option<&str>, unread| state::ShopSlot {
            name: name.map(Into::into),
            unread,
            changed: false,
        };
        let shop = vec![
            shown(Some("Jinx"), false),
            shown(None, false),
            shown(None, true),
            shown(Some("Nobody"), false),
            shown(Some("Lux"), false),
        ];
        let listed = &set::catalog().traits[0];
        let traits = TraitsRead {
            rows: vec![TraitRow {
                name: Some(listed.name.clone()),
                count: 3,
                active: true,
            }],
            more: Some(0),
        };
        let players = vec![
            row(0, Some("Someone"), false, Some(5)),
            row(2, Some(""), true, None),
        ];
        let mut state = GameState::default();
        assert_eq!(state.match_state(), MatchState::default());
        for (reading, t_ms) in [
            (stage(2, 1), 10),
            (gold(30), 20),
            (Reading::Shop { shop: Some(shop) }, 30),
            (board(40), 40),
            (
                Reading::Traits {
                    traits: Some(traits),
                },
                50,
            ),
            (
                Reading::Players {
                    players: Some(players),
                },
                60,
            ),
            (
                Reading::UnitPanel {
                    unit: Some(state::PanelUnit {
                        unit_id: "DA_Jinx19".into(),
                        collab: Some(true),
                    }),
                },
                70,
            ),
        ] {
            state.apply(reading, t_ms);
        }

        let told = state.match_state();
        assert_eq!(checker().see(&told), Vec::<String>::new());
        let stage = told.stage.expect("the round");
        assert_eq!(
            (stage.value.to_string().as_str(), stage.as_of_ms),
            ("2-1", 10)
        );
        assert_eq!(told.gold.map(|g| (g.value, g.as_of_ms)), Some((30, 20)));
        let card = |id: &str| ShopSlot::Card {
            unit_ids: vec![id.into()],
        };
        let unknown = ShopSlot::Card { unit_ids: vec![] };
        assert_eq!(
            told.shop.expect("the shop").value,
            [
                card("DA_Jinx19"),
                ShopSlot::Empty,
                unknown.clone(),
                unknown,
                card("DA_Lux19")
            ]
        );
        let units = told.units.expect("the units");
        assert_eq!((units.value[0].spot, units.as_of_ms), (Spot::Bench(2), 40));
        let instrument = &units.value[1];
        assert_eq!(instrument.unit_id.as_deref(), Some("TFT19_Maracas"));
        assert_eq!(instrument.spot.to_string(), "B3");
        assert_eq!(
            told.traits.expect("the traits").value[0].trait_id,
            listed.id
        );
        let jinx = CollabSign::Unit {
            unit_id: "DA_Jinx19".into(),
            has: true,
        };
        let [sign] = told.collab.as_slice() else {
            panic!("{:?}", told.collab);
        };
        assert_eq!((&sign.value, sign.as_of_ms), (&jinx, 70));
        let who: Vec<_> = told
            .players
            .iter()
            .map(|p| (p.value.place, p.value.name.as_deref(), p.value.you))
            .collect();
        assert_eq!(who, [(1, Some("Someone"), false), (3, None, true)]);
    }

    #[test]
    fn a_covered_value_is_told_as_of_when_it_was_seen_and_a_new_match_tells_nothing() {
        let mut checker = checker();
        let mut fine = |state: &GameState| {
            let told = state.match_state();
            assert_eq!(checker.see(&told), Vec::<String>::new());
            told
        };
        let mut state = GameState::default();
        state.apply(gold(30), 10);
        fine(&state);
        state.apply(Reading::Gold { gold: None }, 20);
        let held = fine(&state).gold.expect("held");
        assert_eq!((held.value, held.as_of_ms), (30, 10));
        assert_eq!(held.since(15), None);
        state.new_match(NewMatch {
            since_ms: 25,
            at_ms: 30,
        });
        assert_eq!(fine(&state).gold, None);
        state.apply(gold(0), 40);
        let told = fine(&state);
        assert_eq!((told.id, told.gold.map(|g| g.value)), (1, Some(0)));
    }
}
