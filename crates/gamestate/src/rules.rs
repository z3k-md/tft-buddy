//! Which changes of a field the game could have made between two reads ([`Rule`]). One it
//! couldn't is no proof of a misread, since the reader misses things while a field is covered, so
//! it costs a second read rather than being refused ([`crate::known`]).
//!
//! Only what the game guarantees within one match is a rule here, and a new match starts from
//! nothing. That leaves some fields without one:
//!
//! - **gold** goes up and down by any amount: a buy, a sale, a round's income;
//! - the **timer** only counts down within a phase, but a phase can end early and the next one
//!   starts anywhere;
//! - the **shop** turns over whole with each reroll and round;
//! - the **board** is whatever the player makes of it.

use crate::known::Rule;
use crate::state::{Augment, BoardRead, Player, Stage, Xp, units_shown};

/// The last round of every stage but the first, whose length differs from set to set.
pub(crate) const LAST_ROUND: u8 = 7;

/// The round goes on to the next one, and never back.
pub const ROUND: Rule<Stage> = Rule {
    same: eq,
    plausible: |was, now| {
        let goes_on = now.stage == was.stage && now.round == was.round + 1;
        let next_stage = now.stage == was.stage + 1 && now.round == 1;
        goes_on || (next_stage && (was.stage == 1 || was.round == LAST_ROUND))
    },
};

/// The level goes up, one at a time.
pub const LEVEL: Rule<u32> = Rule {
    same: eq,
    plausible: |was, now| *now == was + 1,
};

/// XP only grows within a level, and the next level needs more. How much each level needs isn't
/// held to a table: an encounter makes every level cost less in some games. The first two levels
/// need the same, so that one level-up takes a second read.
pub const XP: Rule<Xp> = Rule {
    same: eq,
    plausible: |was, now| {
        now.needed > was.needed || (now.needed == was.needed && now.current > was.current)
    },
};

/// XP the game never shows: a full bar is a level-up. Not a doubtful change but no value at all.
pub fn possible_xp(xp: &Xp) -> bool {
    xp.current < xp.needed
}

/// A streak grows by one, or starts over: at 1 for the first result the other way, and at 0
/// before any. The game shows the 0, so a streak that isn't there is covered, not over.
pub const STREAK: Rule<u32> = Rule {
    same: eq,
    plausible: |was, now| *now <= 1 || *now == was + 1,
};

/// A row of the player list. The list is ordered by HP and HP is only lost, a few rare effects
/// aside, so the HP in each *place* only falls too, whoever stands in it. A name may change with
/// any read: players trade places.
pub const PLAYER: Rule<Player> = Rule {
    same: eq,
    plausible: |was, now| match (was.hp, now.hp) {
        (Some(was), Some(now)) => now <= was,
        _ => true,
    },
};

/// The board is the same while its units are, wherever on it they stand and are drawn.
pub const BOARD: Rule<BoardRead> = Rule {
    same: |a, b| units_shown(a) == units_shown(b),
    plausible: any,
};

/// Augments are only gained, each after the ones before it. One without a name may turn out to be
/// any.
pub const AUGMENTS: Rule<Vec<Augment>> = Rule {
    same: |a, b| a.iter().map(|a| a.icon).eq(b.iter().map(|b| b.icon)),
    plausible: |was, now| {
        let kept = |(was, now): (&Augment, &Augment)| was.icon.is_none() || was.icon == now.icon;
        was.len() <= now.len() && was.iter().zip(now).all(kept)
    },
};

/// A field that can change to anything.
pub const fn free<T: PartialEq>() -> Rule<T> {
    Rule {
        same: eq,
        plausible: any,
    }
}

fn eq<T: PartialEq>(a: &T, b: &T) -> bool {
    a == b
}

fn any<T>(_: &T, _: &T) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Px;
    use crate::state::{BoardUnit, Place, Spot};

    #[test]
    fn the_round_goes_to_the_next_one_only() {
        let ok = |a: (u8, u8), b: (u8, u8)| {
            let stage = |(stage, round)| Stage { stage, round };
            (ROUND.plausible)(&stage(a), &stage(b))
        };
        assert!(ok((2, 1), (2, 2)));
        assert!(ok((2, 7), (3, 1)));
        // Stage 1 is three or four rounds long, by the set.
        assert!(ok((1, 3), (2, 1)) && ok((1, 4), (2, 1)));
        assert!(!ok((2, 5), (2, 4)), "back");
        assert!(!ok((3, 1), (2, 7)), "back a stage");
        assert!(!ok((2, 1), (2, 3)), "a round skipped");
        assert!(!ok((2, 1), (3, 1)), "a stage cut short");
        assert!(!ok((2, 1), (7, 1)));
    }

    #[test]
    fn the_level_goes_up_by_one() {
        assert!((LEVEL.plausible)(&4, &5));
        assert!(!(LEVEL.plausible)(&4, &6));
        assert!(!(LEVEL.plausible)(&4, &3));
    }

    #[test]
    fn xp_grows_within_a_level_and_the_next_needs_more() {
        let xp = |current, needed| Xp { current, needed };
        let ok = |a, b| (XP.plausible)(&a, &b);
        assert!(ok(xp(2, 20), xp(10, 20)), "bought twice");
        assert!(ok(xp(18, 20), xp(2, 36)), "a level up");
        assert!(ok(xp(16, 18), xp(0, 34)), "with the cheaper levels");
        assert!(!ok(xp(10, 20), xp(2, 20)), "lost");
        assert!(!ok(xp(2, 20), xp(2, 10)), "a level down");
        assert!(possible_xp(&xp(0, 58)) && !possible_xp(&xp(20, 20)));
    }

    #[test]
    fn a_streak_grows_by_one_or_starts_over() {
        let ok = |a, b| (STREAK.plausible)(&a, &b);
        assert!(ok(0, 1) && ok(5, 6) && ok(8, 1) && ok(3, 0));
        assert!(!ok(5, 4) && !ok(1, 3) && !ok(12, 2));
    }

    #[test]
    fn a_board_is_its_units_wherever_they_stand() {
        let unit = |place, column, star, id: Option<&str>| BoardUnit {
            place,
            spot: Spot::Hex { row: 0, column },
            star,
            unit_id: id.map(Into::into),
            look: None,
            bar: Px::default(),
            body: Px::default(),
        };
        let board = |t_ms, units| BoardRead {
            t_ms,
            enemies: false,
            covered: false,
            dragging: false,
            in_hand: None,
            units,
            instruments: None,
        };
        let jinx = |column| unit(Place::Board, column, Some(2), Some("DA_Jinx19"));
        let unnamed = |column| unit(Place::Board, column, Some(1), None);
        let was = board(1, vec![jinx(0), unnamed(3)]);
        let same = |units| (BOARD.same)(&was, &board(2, units));
        assert!(same(vec![unnamed(1), jinx(5)]));
        assert!(!same(vec![jinx(0)]), "a unit gone");
        let lux = unit(Place::Board, 0, Some(2), Some("DA_Lux19"));
        assert!(!same(vec![lux, unnamed(3)]), "another unit");
        let starred = unit(Place::Board, 3, Some(2), None);
        assert!(!same(vec![jinx(0), starred]), "a star up");
        let benched = unit(Place::Bench, 3, Some(1), None);
        assert!(!same(vec![jinx(0), benched]), "a unit benched");
    }

    #[test]
    fn a_places_hp_falls_and_its_name_may_change() {
        let row = |name: &str, hp| Player {
            slot: 2,
            name: Some(name.into()),
            hp,
            you: false,
            id: None,
        };
        let ok = |a, b| (PLAYER.plausible)(&a, &b);
        assert!(ok(row("a", Some(80)), row("b", Some(71))));
        assert!(ok(row("a", None), row("a", Some(80))));
        assert!(!ok(row("a", Some(80)), row("a", Some(82))));
    }
}
