//! Units followed and named over boards and shops made up here, through what [`Units`] shows of them.

use std::time::Duration;

use buddy_match::SHOP_SLOTS;
use buddy_set::TOWER;

use super::follow::GONE_MS;
use super::*;
use crate::sight::USUAL_SIZE;
use crate::state::{ShopSlot, TraitRow, TraitsRead};
use crate::testing;

const JINX: &str = "DA_Jinx19";
const LUX: &str = "DA_Lux19";

/// A unit read: what it looks like, by a number, and what its picture says.
fn unit(spot: Spot, star: u8, looks: usize, says: Says) -> BoardUnit {
    BoardUnit {
        look: Some(look(Sign::along(looks), says)),
        ..testing::unit(spot, star)
    }
}

/// The unit with its bar lower than another's on its spot: it was put down there, or is a shorter one.
fn lower(unit: BoardUnit) -> BoardUnit {
    let bar = Px {
        y: unit.bar.y + 7,
        ..unit.bar
    };
    BoardUnit { bar, ..unit }
}

/// A look that says so as surely as one can.
fn look(sign: Sign, says: Says) -> Look {
    let near = Sight::shared().toward(match &says {
        Says::Champion(id) => Some((id, 1.0)),
        _ => None,
    });
    Look { sign, near, says }
}

/// The unit, its picture this near to a champion.
fn like(id: &str, how: f32, unit: BoardUnit) -> BoardUnit {
    let mut look = unit.look.expect("a look");
    look.near = Sight::shared().toward(Some((id, how)));
    BoardUnit {
        look: Some(look),
        ..unit
    }
}

fn is(id: &str) -> Says {
    Says::Champion(id.into())
}

const BENCH: Spot = Spot::Bench(0);
const HEX: Spot = Spot::Hex { row: 3, column: 2 };

/// The bar of a unit at `x`, `y`.
fn bar(x: u32, y: u32) -> Px {
    let (w, h) = (116, 9);
    Px { x, y, w, h }
}

fn jinx_at(spot: Spot, bar: Px) -> BoardUnit {
    BoardUnit {
        bar,
        ..unit(spot, 1, 0, is(JINX))
    }
}

fn lux_at(spot: Spot, bar: Px) -> BoardUnit {
    BoardUnit {
        bar,
        ..unit(spot, 1, 3, is(LUX))
    }
}

const JINXS: Px = Px {
    x: 700,
    y: 400,
    w: 116,
    h: 9,
};

fn board(t_ms: u64, units: &[BoardUnit]) -> BoardRead {
    BoardRead {
        t_ms,
        enemies: false,
        covered: false,
        dragging: false,
        in_hand: None,
        units: units.to_vec(),
        instruments: None,
    }
}

/// Reads the same board every 100 ms over `[from, to]`: the names it ends with.
fn names(u: &mut Units, from: u64, to: u64, units: &[BoardUnit]) -> Vec<Option<String>> {
    let mut last = Vec::new();
    for t in (from..=to).step_by(100) {
        let mut read = board(t, units);
        u.board(&mut read);
        last = read.units.into_iter().map(|u| u.unit_id).collect();
    }
    last
}

fn shop(u: &mut Units, t_ms: u64, cards: [&str; SHOP_SLOTS]) {
    let slots = cards.map(|c| ShopSlot {
        name: (!c.is_empty()).then(|| c.into()),
        unread: false,
        changed: false,
    });
    u.shop(&slots, t_ms);
}

const FULL: [&str; SHOP_SLOTS] = ["Jinx", "Lux", "Jinx", "Ashe", "Viego"];

/// Her card is in the shop at `t_ms`, and gone 100 ms later.
fn buy_jinx(u: &mut Units, t_ms: u64) {
    shop(u, t_ms, FULL);
    shop(u, t_ms + 100, ["", "Lux", "Jinx", "Ashe", "Viego"]);
}

fn id(name: &str) -> Vec<Option<String>> {
    vec![Some(name.into())]
}

#[test]
fn looks_name_a_unit_together() {
    let mut u = Units::default();
    // Like Jinx, but not enough for one look to say so.
    let looks = |id| [like(id, 0.42, unit(BENCH, 1, 0, Says::Stranger))];
    names(&mut u, 0, 0, &[]);
    let mut read = board(100, &looks(JINX));
    assert!(u.board(&mut read), "more looks would settle it");
    assert_eq!(read.units[0].unit_id, None);
    // Looks at the same moment say little more than one.
    assert_eq!(names(&mut u, 200, 500, &looks(JINX)), [None]);
    assert_eq!(names(&mut u, 600, 3_500, &looks(JINX)), id(JINX));
    // A few looks that say someone else change nothing; many do.
    assert_eq!(names(&mut u, 3_600, 3_800, &looks(LUX)), id(JINX));
    assert_eq!(names(&mut u, 3_900, 7_000, &looks(LUX)), [None]);
    // One that stood there before the board came into sight takes a single look.
    let another = [like(LUX, 0.42, unit(BENCH, 1, 5, Says::Stranger))];
    assert_eq!(names(&mut u, 40_000, 40_000, &another), id(LUX));
}

#[test]
fn a_unit_is_newly_named_once() {
    let mut u = Units::default();
    let seen = [unit(BENCH, 1, 0, is(JINX))];
    let mut named = Vec::new();
    for t in (0..2_000).step_by(100) {
        u.board(&mut board(t, &seen));
        named.extend(u.newly_named(t).into_iter().map(|n| (t, n)));
    }
    let [(t, (how, took, looks))] = named[..] else {
        panic!("{named:?}");
    };
    assert_eq!((how, took), ("looks", Duration::from_millis(t)));
    assert_eq!(u64::from(looks), t / 100 + 1);
}

#[test]
fn the_units_followed_tell_what_each_way_says() {
    let mut u = Units::default();
    names(&mut u, 0, 1_000, &[]);
    buy_jinx(&mut u, 1_000);
    names(&mut u, 1_200, 2_700, &[unit(BENCH, 1, 3, Says::Stranger)]);
    names(&mut u, 2_800, 9_000, &[unit(BENCH, 1, 3, is(LUX))]);
    let unit = u.followed().next().unwrap();
    assert_eq!((unit.spot, unit.star), (BENCH, Some(1)));
    assert_eq!((unit.name, unit.bought.as_deref()), (None, Some(JINX)));
    let near = |id| unit.near.iter().find(|(n, _)| *n == id).unwrap().1;
    assert!(near(LUX) > 0.5 && near(LUX) < 1.0 && near(JINX) == 0.0);
    // Off the board, it's no longer one of them.
    names(&mut u, 9_100, 9_100, &[]);
    assert_eq!(u.followed().count(), 0);
}

#[test]
fn a_very_sure_look_names_a_unit_at_once() {
    let mut u = Units::default();
    names(&mut u, 0, 0, &[]);
    let jinx = [unit(BENCH, 1, 0, is(JINX))];
    assert_eq!(names(&mut u, 100, 100, &jinx), id(JINX));
}

#[test]
fn a_unit_under_a_panel_is_remembered_until_it_goes() {
    let back_after = |covered: bool| {
        let mut u = Units::default();
        names(&mut u, 0, 100, &[unit(BENCH, 1, 0, is(JINX))]);
        for t in (200..200 + 2 * GONE_MS).step_by(100) {
            let mut read = board(t, &[]);
            read.covered = covered;
            u.board(&mut read);
        }
        let back = [unit(HEX, 1, 0, Says::Stranger)];
        names(&mut u, 200 + 2 * GONE_MS, 200 + 2 * GONE_MS, &back)
    };
    assert_eq!(back_after(true), id(JINX));
    assert_eq!(back_after(false), [None]);
}

#[test]
fn a_bought_unit_has_its_cards_name_wherever_it_goes() {
    let mut u = Units::default();
    names(&mut u, 0, 1_000, &[]);
    buy_jinx(&mut u, 1_000);
    let new = |spot| [unit(spot, 1, 3, Says::Stranger)];
    assert_eq!(names(&mut u, 1_200, 2_700, &new(BENCH)), id(JINX));
    // Dragged, it is off every spot for a while, and then on another.
    assert_eq!(names(&mut u, 2_800, 3_700, &[]), []);
    assert_eq!(names(&mut u, 3_800, 3_800, &new(HEX)), id(JINX));
    // A tooltip over it says nothing against it.
    let covered = [unit(HEX, 1, 9, Says::Nothing)];
    assert_eq!(names(&mut u, 3_900, 9_000, &covered), id(JINX));
}

#[test]
fn a_covered_unit_keeps_its_name() {
    let mut u = Units::default();
    let jinx = [unit(BENCH, 1, 0, is(JINX))];
    let covered = [unit(BENCH, 1, 9, Says::Nothing)];
    assert_eq!(names(&mut u, 0, 1_000, &jinx), id(JINX));
    assert_eq!(names(&mut u, 1_100, 3_000, &covered), id(JINX));
    // After a fight too, until the tooltip is off someone else.
    assert_eq!(names(&mut u, 40_000, 41_000, &covered), id(JINX));
    let lux = [lower(unit(BENCH, 1, 3, is(LUX)))];
    assert_eq!(names(&mut u, 41_100, 41_100, &lux), id(LUX));
}

#[test]
fn a_named_unit_may_look_like_no_one() {
    let mut u = Units::default();
    let both = |sign, says: Says| {
        let odd = |spot| unit(spot, 1, sign, says.clone());
        [odd(BENCH), odd(HEX)]
    };
    let jinx = Some(JINX.to_owned());
    names(&mut u, 0, 100, &[unit(HEX, 1, 0, is(JINX))]);
    // Lit up as it lands, and then as an item lands on it.
    let odd = |sign| [unit(HEX, 1, sign, Says::Stranger)];
    assert_eq!(names(&mut u, 200, 1_000, &odd(5)), id(JINX));
    assert_eq!(names(&mut u, 1_100, 4_000, &odd(6)), id(JINX));
    // Once its bar has moved, one look that's sure it's another is enough.
    assert_eq!(
        names(&mut u, 4_100, 4_100, &[lower(unit(HEX, 1, 7, is(LUX)))]),
        id(LUX)
    );
    // A fight changes no one on the board, but the bench may: there it must still look like them.
    names(&mut u, 5_000, 5_000, &both(0, is(JINX)));
    let later = |id| both(5, Says::Stranger).map(|unit| lower(like(id, 0.3, unit)));
    assert_eq!(names(&mut u, 40_000, 40_000, &later(LUX)), [None, jinx]);
    names(&mut u, 40_100, 40_100, &both(0, is(JINX)));
    let still = names(&mut u, 80_000, 80_000, &later(JINX));
    assert_eq!(still, [Some(JINX.to_owned()), Some(JINX.to_owned())]);
}

#[test]
fn one_beneath_another_is_known_by_its_bar() {
    let mut u = Units::default();
    let jinx = jinx_at(HEX, bar(100, 200));
    let lux = lux_at(BENCH, bar(100, 900));
    let both = [Some(JINX.to_owned()), Some(LUX.to_owned())];
    assert_eq!(names(&mut u, 0, 500, &[jinx.clone(), lux]), both);
    // Lux over Jinx: both pictures are of Lux.
    let mut hidden = lux_at(HEX, bar(100, 202));
    hidden.look = Some(look(Sign::along(4), is(LUX)));
    let over = lux_at(HEX, bar(100, 170));
    assert_eq!(names(&mut u, 600, 2_000, &[hidden.clone(), over]), both);
    // With no other over it, one that looks like Lux is Lux.
    assert_eq!(names(&mut u, 4_100, 4_100, &[jinx]), id(JINX));
    assert_eq!(names(&mut u, 4_200, 4_200, &[hidden]), id(LUX));
}

#[test]
fn one_missed_for_a_moment_stays_while_another_is_held_over_it() {
    let mut u = Units::default();
    let jinx = jinx_at(HEX, JINXS);
    let lux = lux_at(BENCH, bar(100, 900));
    let both = [jinx.clone(), lux.clone()];
    let named = [Some(JINX.to_owned()), Some(LUX.to_owned())];
    assert_eq!(names(&mut u, 0, 500, &both), named);
    names(&mut u, 600, 600, std::slice::from_ref(&lux));
    // By now both pictures are of Lux.
    let over = [lux_at(HEX, bar(690, 360)), lux_at(HEX, JINXS)];
    let (before, mut last) = (stand([(HEX, JINX), (BENCH, LUX)]), Vec::new());
    for t in (700..=700 + 2 * GONE_MS).step_by(100) {
        last = told(&mut u, t, true, &over);
    }
    assert_eq!(last, before);
}

/// The names of Jinx, standing still, and of the unit held over her, whose picture is of her too.
fn over_jinx(there: &[BoardUnit]) -> Vec<Option<String>> {
    let mut u = Units::default();
    let jinx = jinx_at(HEX, bar(100, 200));
    let before: Vec<_> = there.iter().chain([&jinx]).cloned().collect();
    names(&mut u, 0, 500, &before);
    let over = jinx_at(HEX, bar(140, 200));
    names(&mut u, 600, 2_000, &[jinx, over])
}

#[test]
fn one_held_over_another_is_the_one_that_left() {
    let jinx = || Some(JINX.to_owned());
    let lux = unit(BENCH, 1, 3, is(LUX));
    let named = over_jinx(std::slice::from_ref(&lux));
    assert_eq!(named, [jinx(), Some(LUX.into())]);
    // Of two that left it may be either, and with none gone who knows whose it is. No one is said to
    // stand there then but the one beneath.
    let ashe = unit(Spot::Bench(1), 1, 5, is("DA_Ashe19"));
    assert_eq!(over_jinx(&[lux, ashe]), [jinx()]);
    assert_eq!(over_jinx(&[]), [jinx()]);
}

/// Who's said to stand where on a board, with a unit in the player's hand or none.
fn told(u: &mut Units, t_ms: u64, dragging: bool, units: &[BoardUnit]) -> Vec<(Spot, String)> {
    let mut read = board(t_ms, units);
    read.dragging = dragging;
    u.board(&mut read);
    let told = read.units.into_iter();
    let mut told: Vec<_> = told
        .map(|u| (u.spot, u.unit_id.unwrap_or_default()))
        .collect();
    told.sort();
    told
}

fn stand(there: [(Spot, &str); 2]) -> Vec<(Spot, String)> {
    let mut there = there.map(|(spot, id)| (spot, id.to_owned())).to_vec();
    there.sort();
    there
}

#[test]
fn one_in_the_hand_is_where_it_was_until_its_let_go() {
    let mut u = Units::default();
    let jinx = jinx_at(HEX, JINXS);
    let before = stand([(HEX, JINX), (BENCH, LUX)]);
    let on_bench = [jinx.clone(), lux_at(BENCH, bar(100, 900))];
    names(&mut u, 0, 1_000, &on_bench);
    assert_eq!(told(&mut u, 1_100, true, &on_bench), before);
    // Over an empty hex, off every hex's middle, and over Jinx, whose picture is of Lux by then.
    let empty = Spot::Hex { row: 2, column: 1 };
    let carried = [jinx.clone(), lux_at(empty, bar(300, 700))];
    assert_eq!(told(&mut u, 1_200, true, &carried), before);
    let mut under = lux_at(HEX, JINXS);
    let over = lux_at(HEX, bar(690, 360));
    assert_eq!(
        told(&mut u, 1_300, true, &[over.clone(), under.clone()]),
        before
    );
    assert_eq!(
        told(&mut u, 1_400, true, &[over.clone(), under.clone()]),
        before
    );
    // So close that her bar is hidden.
    let hiding = lux_at(HEX, bar(690, 395));
    assert_eq!(told(&mut u, 1_500, true, &[hiding]), before);
    // Let go, they've changed places, though the game shows Jinx there a little longer.
    under = lux_at(HEX, JINXS);
    let after = stand([(HEX, LUX), (BENCH, JINX)]);
    assert_eq!(told(&mut u, 1_600, false, &[over, under]), after);
    let settled = [lux_at(HEX, JINXS), jinx_at(BENCH, bar(100, 900))];
    assert_eq!(told(&mut u, 1_800, false, &settled), after);
}

#[test]
fn of_two_never_seen_apart_neither_is_named_till_one_moves() {
    let both = |x| [lux_at(HEX, bar(x, 360)), jinx_at(HEX, JINXS)];
    let mut u = Units::default();
    assert_eq!(told(&mut u, 100, true, &both(690)), []);
    assert_eq!(told(&mut u, 200, true, &both(690)), []);
    let jinx = [(HEX, JINX.to_owned())];
    assert_eq!(told(&mut u, 300, true, &both(640)), jinx);
    assert_eq!(told(&mut u, 400, true, &both(640)), jinx);
    // Moved while no board was read, one alone on its spot may be in the hand or not.
    let empty = Spot::Hex { row: 1, column: 1 };
    let elsewhere = [jinx_at(HEX, JINXS), lux_at(empty, bar(300, 500))];
    let there = stand([(HEX, JINX), (empty, LUX)]);
    assert_eq!(told(&mut u, 30_000, true, &elsewhere), there);
    // Its outline tells at once which one is in the hand.
    let mut u = Units::default();
    let mut read = board(100, &both(690));
    (read.dragging, read.in_hand) = (true, Some(0));
    u.board(&mut read);
    assert_eq!(read.units.len(), 1);
    assert_eq!(read.units[0].unit_id.as_deref(), Some(JINX));
}

#[test]
fn one_held_over_an_empty_hex_as_the_board_comes_into_sight_isnt_put_down_there() {
    let mut u = Units::default();
    let hex = |row, column| Spot::Hex { row, column };
    let at = |spot, x| [jinx_at(HEX, JINXS), lux_at(spot, bar(x, 500))];
    let mut read = board(100, &at(hex(1, 1), 300));
    (read.dragging, read.in_hand) = (true, Some(1));
    u.board(&mut read);
    assert!(read.units.iter().map(|u| u.spot).eq([HEX]));
    // Nor where it's carried past, until it's let go.
    let jinx = [(HEX, JINX.to_owned())];
    assert_eq!(told(&mut u, 200, true, &at(hex(1, 2), 460)), jinx);
    let there = stand([(HEX, JINX), (hex(1, 3), LUX)]);
    assert_eq!(told(&mut u, 300, false, &at(hex(1, 3), 620)), there);
}

#[test]
fn whatever_is_over_a_unit_that_hasnt_moved_it_keeps_its_name() {
    let mut u = Units::default();
    let jinx = [jinx_at(HEX, JINXS)];
    names(&mut u, 0, 5_000, &jinx);
    let hidden = [lux_at(HEX, JINXS)];
    assert_eq!(names(&mut u, 5_100, 7_000, &hidden), id(JINX));
    assert_eq!(names(&mut u, 7_100, 7_200, &jinx), id(JINX));
    // Until it has looked like someone else for as long as the name took to earn.
    assert_eq!(names(&mut u, 7_300, 11_000, &hidden), id(LUX));
}

#[test]
fn a_unit_put_down_looking_like_no_one_is_the_one_that_left() {
    let jinx = Some(JINX.to_owned());
    let moved = |put_down: &[BoardUnit]| {
        let mut u = Units::default();
        names(&mut u, 0, 100, &[unit(BENCH, 1, 0, is(JINX))]);
        names(&mut u, 200, 1_000, &[]);
        names(&mut u, 1_100, 1_100, put_down)
    };
    // Lit up, it's about as near to its own champion as to any.
    let lit = like(JINX, 0.3, unit(HEX, 1, 5, Says::Stranger));
    assert_eq!(moved(std::slice::from_ref(&lit)), [jinx]);
    // Of two that came, either may be it. One with other stars isn't, nor is one like another.
    let two = [lit.clone(), unit(Spot::Bench(1), 1, 6, Says::Stranger)];
    assert_eq!(moved(&two), [None, None]);
    let starred = BoardUnit {
        star: Some(3),
        ..lit.clone()
    };
    assert_eq!(moved(&[starred]), [None]);
    assert_eq!(moved(&[like(LUX, 0.42, lit)]), [None]);
}

/// Each look alone leaves both open; together they say Lux.
#[test]
fn looks_that_add_up_to_another_champion_outweigh_being_the_only_one() {
    let mut u = Units::default();
    names(&mut u, 0, 100, &[unit(HEX, 1, 0, is(JINX))]);
    let sight = Sight::shared();
    let both = |lux, jinx| {
        let (lux, jinx) = (
            sight.toward(Some((LUX, lux))),
            sight.toward(Some((JINX, jinx))),
        );
        lux.into_iter().zip(jinx).map(|(a, b)| a.max(b)).collect()
    };
    let mut like_both = lower(unit(HEX, 1, 5, Says::Stranger));
    like_both.look.as_mut().unwrap().near = both(0.62, 0.46);
    let lux = [like_both];
    let mut read = board(200, &lux);
    assert!(u.board(&mut read), "more looks would settle it");
    assert_eq!(names(&mut u, 300, 7_000, &lux), id(LUX));
    assert!(!u.board(&mut board(7_100, &lux)), "settled");
}

#[test]
fn a_unit_bought_as_another_is_sold_isnt_the_one_sold() {
    let lit = like(JINX, 0.3, unit(BENCH, 1, 5, Says::Stranger));
    let mut u = Units::default();
    names(&mut u, 0, 1_000, &[unit(HEX, 1, 0, is(JINX))]);
    shop(&mut u, 1_000, FULL);
    shop(&mut u, 1_100, ["Jinx", "", "Jinx", "Ashe", "Viego"]);
    names(&mut u, 1_100, 1_100, &[]);
    assert_eq!(names(&mut u, 1_200, 1_200, &[lit]), [None]);
}

/// The bench's slots put a bar where the last one was.
#[test]
fn a_unit_bought_into_the_slot_of_one_just_sold_isnt_the_one_sold() {
    for read_empty in [true, false] {
        let mut u = Units::default();
        names(&mut u, 0, 4_000, &[jinx_at(BENCH, JINXS)]);
        shop(&mut u, 4_000, FULL);
        shop(&mut u, 4_100, ["Jinx", "", "Jinx", "Ashe", "Viego"]);
        if read_empty {
            names(&mut u, 4_100, 4_100, &[]);
        }
        let seen = [lux_at(BENCH, JINXS)];
        assert_eq!(names(&mut u, 4_200, 4_200, &seen), id(LUX));
    }
    // Sold with no buy, and another put there.
    let mut u = Units::default();
    names(&mut u, 0, 4_000, &[jinx_at(BENCH, JINXS)]);
    names(&mut u, 4_100, 4_100, &[]);
    let vague = BoardUnit {
        bar: JINXS,
        ..like(LUX, 0.42, unit(BENCH, 1, 5, Says::Stranger))
    };
    assert_eq!(names(&mut u, 4_200, 4_200, &[vague]), [None]);
}

#[test]
fn a_unit_whose_stars_cant_be_read_has_the_ones_it_had() {
    let mut u = Units::default();
    names(&mut u, 0, 100, &[unit(HEX, 2, 0, is(JINX))]);
    let mut read = board(200, &[unit(HEX, 2, 0, is(JINX))]);
    read.units[0].star = None;
    u.board(&mut read);
    assert_eq!(read.units[0].star, Some(2));
}

#[test]
fn a_look_sure_its_another_isnt_outvoted_by_the_looks_before() {
    let mut u = Units::default();
    names(&mut u, 0, 20_000, &[unit(HEX, 1, 0, is(JINX))]);
    let lux = [lower(unit(HEX, 1, 0, is(LUX)))];
    assert_eq!(names(&mut u, 20_100, 20_100, &lux), id(LUX));
    // It was only another carried past: the unit is remembered.
    let jinx = [unit(HEX, 1, 0, is(JINX))];
    assert_eq!(names(&mut u, 20_200, 20_200, &jinx), id(JINX));
}

#[test]
fn odd_looks_that_add_up_to_another_champion_are_another_unit() {
    let mut u = Units::default();
    names(&mut u, 0, 100, &[unit(HEX, 1, 0, is(JINX))]);
    let lux = [lower(like(LUX, 0.42, unit(HEX, 1, 5, Says::Stranger)))];
    assert_eq!(names(&mut u, 200, 400, &lux), id(JINX));
    assert_eq!(names(&mut u, 500, 7_000, &lux), id(LUX));
}

#[test]
fn a_name_goes_with_its_unit() {
    let mut u = Units::default();
    names(&mut u, 0, 1_000, &[]);
    buy_jinx(&mut u, 1_000);
    let jinx = |spot| unit(spot, 1, 3, Says::Stranger);
    let other = |spot| lower(unit(spot, 1, 4, Says::Stranger));
    assert_eq!(names(&mut u, 1_200, 2_700, &[jinx(BENCH)]), id(JINX));
    // Another unit where it stood is not it.
    let mut swapped = names(&mut u, 2_800, 2_800, &[other(BENCH), jinx(HEX)]);
    assert_eq!(swapped, [None, Some(JINX.into())]);
    swapped = names(&mut u, 2_900, 2_900, &[jinx(BENCH), other(HEX)]);
    assert_eq!(swapped, [Some(JINX.into()), None]);
    // Sold, and remembered no longer than a drag takes.
    names(&mut u, 3_000, 3_000 + GONE_MS, &[other(HEX)]);
    assert_eq!(names(&mut u, 6_100, 6_100, &[jinx(BENCH)]), [None]);
}

#[test]
fn two_names_that_differ_name_no_one() {
    let mut u = Units::default();
    names(&mut u, 0, 1_000, &[]);
    buy_jinx(&mut u, 1_000);
    let stranger = [unit(BENCH, 1, 3, Says::Stranger)];
    assert_eq!(names(&mut u, 1_200, 2_700, &stranger), id(JINX));
    let lux = [unit(BENCH, 1, 3, is(LUX))];
    // Its bar hasn't moved, so it takes them a while to say it's another.
    assert_eq!(names(&mut u, 2_800, 3_800, &lux), id(JINX));
    assert_eq!(names(&mut u, 3_900, 9_000, &lux), [None]);
}

#[test]
fn two_buys_at_once_are_told_apart_only_by_their_pictures() {
    let bought = |second: Says| {
        let mut u = Units::default();
        names(&mut u, 0, 1_000, &[]);
        shop(&mut u, 1_000, FULL);
        shop(&mut u, 1_100, ["", "", "Jinx", "Ashe", "Viego"]);
        let units = [
            unit(BENCH, 1, 3, Says::Stranger),
            unit(Spot::Bench(1), 1, 4, second),
        ];
        names(&mut u, 1_200, 2_700, &units)
    };
    assert_eq!(bought(Says::Stranger), [None, None]);
    // The one seen to be Lux leaves the other Jinx.
    let both = [Some(JINX.into()), Some(LUX.into())];
    assert_eq!(bought(is(LUX)), both);
}

#[test]
fn of_two_bought_a_star_up_takes_only_the_one_it_needs() {
    // Two Jinx are held, and two more bought: three merge, and the fourth is left over.
    let mut u = Units::default();
    let one = |spot, looks| unit(spot, 1, looks, Says::Stranger);
    names(&mut u, 0, 1_000, &[one(HEX, 3), one(BENCH, 3)]);
    shop(&mut u, 1_000, FULL);
    shop(&mut u, 1_100, ["", "Lux", "", "Ashe", "Viego"]);
    let after = [unit(HEX, 2, 3, Says::Stranger), one(Spot::Bench(1), 4)];
    let both = [Some(JINX.to_owned()), Some(JINX.to_owned())];
    assert_eq!(names(&mut u, 1_200, 3_000, &after), both);
}

#[test]
fn a_unit_that_lands_before_its_own_card_is_seen_to_go_isnt_another_buys() {
    // Lux merged with copies nobody could make out; Jinx lands before the shop is read again.
    let mut u = Units::default();
    names(&mut u, 0, 1_000, &[]);
    shop(&mut u, 1_000, FULL);
    shop(&mut u, 1_100, ["Jinx", "", "Jinx", "Ashe", "Viego"]);
    let jinx = [unit(BENCH, 1, 3, Says::Stranger)];
    assert_eq!(names(&mut u, 2_000, 2_900, &jinx), [None]);
    shop(&mut u, 3_000, ["", "", "Jinx", "Ashe", "Viego"]);
    assert_eq!(names(&mut u, 3_000, 9_000, &jinx), [None]);
}

#[test]
fn a_unit_that_came_as_another_starred_up_isnt_the_buys() {
    // Jinx goes into a third copy of herself, read too raggedly to be sure of, as another
    // unit is put down.
    let mut u = Units::default();
    let one = |spot, looks| unit(spot, 1, looks, Says::Stranger);
    names(&mut u, 0, 1_000, &[one(HEX, 3)]);
    buy_jinx(&mut u, 1_000);
    let after = [unit(HEX, 2, 3, Says::Stranger), one(BENCH, 4)];
    assert_eq!(names(&mut u, 1_200, 9_000, &after), [None, None]);
}

#[test]
fn a_unit_moved_as_a_buy_lands_isnt_it() {
    // Jinx lands and is lost from sight for a moment as another unit is put on the board,
    // where it looks different.
    let mut u = Units::default();
    let one = |spot, looks| unit(spot, 1, looks, Says::Stranger);
    let there = one(Spot::Bench(1), 4);
    names(&mut u, 0, 1_000, std::slice::from_ref(&there));
    buy_jinx(&mut u, 1_000);
    names(&mut u, 1_200, 1_800, &[one(BENCH, 3), there]);
    let mut moved = one(HEX, 5);
    moved.look = Some(look(Sign::leaning(5, 4), Says::Stranger));
    assert_eq!(names(&mut u, 1_900, 4_000, &[moved.clone()]), [None]);
    let back = [one(BENCH, 3), moved];
    assert_eq!(names(&mut u, 4_100, 4_100, &back), [None, None]);
}

#[test]
fn a_unit_there_before_the_buy_isnt_its() {
    let mut u = Units::default();
    names(&mut u, 0, 1_000, &[]);
    let there = [unit(BENCH, 1, 3, Says::Stranger)];
    names(&mut u, 1_100, 1_100, &there);
    buy_jinx(&mut u, 2_000);
    assert_eq!(names(&mut u, 2_200, 9_000, &there), [None]);
}

#[test]
fn a_buy_made_in_a_fight_is_matched_when_the_board_comes_back() {
    let after_a_fight = |units: &[BoardUnit]| {
        let mut u = Units::default();
        let there = unit(HEX, 1, 5, Says::Stranger);
        names(&mut u, 0, 1_000, std::slice::from_ref(&there));
        buy_jinx(&mut u, 19_900);
        let mut units = units.to_vec();
        units.push(there);
        names(&mut u, 40_000, 42_000, &units)
    };
    let new = |slot, looks, says| unit(Spot::Bench(slot), 1, looks, says);
    // All that changed is one more unit.
    let one = after_a_fight(&[new(0, 3, Says::Stranger)]);
    assert_eq!(one, [Some(JINX.into()), None]);
    // An orb or a carousel brought another: either could be it, but for its picture.
    let two = |says| after_a_fight(&[new(0, 3, Says::Stranger), new(1, 4, says)]);
    assert_eq!(two(Says::Stranger), [None, None, None]);
    assert_eq!(two(is(JINX)), [None, Some(JINX.into()), None]);
}

#[test]
fn a_unit_that_comes_long_after_a_buy_isnt_its() {
    let mut u = Units::default();
    let new = [unit(BENCH, 1, 3, Says::Stranger)];
    names(&mut u, 0, 1_000, &[]);
    buy_jinx(&mut u, 1_000);
    names(&mut u, 1_200, 4_000, &[]);
    assert_eq!(names(&mut u, 4_100, 9_000, &new), [None]);
}

#[test]
fn a_star_up_keeps_its_copies_name() {
    let mut u = Units::default();
    names(&mut u, 0, 1_000, &[]);
    buy_jinx(&mut u, 1_000);
    let one = |spot| unit(spot, 1, 3, Says::Stranger);
    names(&mut u, 1_200, 3_000, &[one(HEX)]);
    // Two more from an orb, and the three merge.
    names(
        &mut u,
        3_100,
        3_200,
        &[one(HEX), one(BENCH), one(Spot::Bench(1))],
    );
    let two = [unit(HEX, 2, 3, Says::Stranger)];
    assert_eq!(names(&mut u, 3_300, 3_300, &two), id(JINX));
}

#[test]
fn a_unit_keeps_its_name_through_the_flash_of_a_star_up() {
    let mut u = Units::default();
    names(&mut u, 0, 100, &[unit(HEX, 1, 0, is(JINX))]);
    let lit = [unit(HEX, 2, 5, Says::Stranger)];
    assert_eq!(names(&mut u, 200, 1_000, &lit), id(JINX));
    // A star less, or two more, is another unit.
    let one = [unit(HEX, 1, 6, Says::Stranger)];
    assert_eq!(names(&mut u, 1_100, 1_100, &one), [None]);
}

#[test]
fn a_buy_that_stars_up_names_what_it_made() {
    let mut u = Units::default();
    let one = |spot| unit(spot, 1, 3, Says::Stranger);
    names(&mut u, 0, 1_000, &[one(HEX), one(BENCH)]);
    buy_jinx(&mut u, 1_000);
    let two = [unit(HEX, 2, 3, Says::Stranger)];
    assert_eq!(names(&mut u, 1_200, 3_000, &two), id(JINX));
}

const BRAUM: &str = "DA_Braum19";
const AMUMU: &str = "DA_Amumu19";

/// Braum's traits, and Amumu's own when he's there.
fn list(amumu: bool) -> TraitsRead {
    let row = |name: &str, active| TraitRow {
        name: Some(name.into()),
        count: 1,
        active,
    };
    let mut rows = vec![row("Illbeats", false), row("Juggernaut", false)];
    if amumu {
        rows.insert(0, row("Emo", true));
    }
    TraitsRead {
        rows,
        more: Some(0),
    }
}

/// Reads the same board and list every 100 ms over `[from, to]`: the names it ends with.
fn fitted(
    u: &mut Units,
    (from, to): (u64, u64),
    units: &[BoardUnit],
    (list, changed_ms): (&TraitsRead, u64),
    level: u32,
) -> Vec<Option<String>> {
    let mut last = Vec::new();
    for t in (from..=to).step_by(100) {
        let mut read = board(t, units);
        u.board(&mut read);
        u.fit(&mut read, Some(Beside { list, changed_ms }), Some(level));
        last = read.units.into_iter().map(|u| u.unit_id).collect();
    }
    last
}

/// Braum, whom his picture names, and a stranger beside him.
fn braum_and_a_stranger() -> [BoardUnit; 2] {
    [
        unit(HEX, 1, 0, is(BRAUM)),
        unit(Spot::Hex { row: 3, column: 4 }, 1, 1, Says::Stranger),
    ]
}

#[test]
fn the_trait_list_names_a_unit_no_one_else_could() {
    let (mut u, units, list) = (Units::default(), braum_and_a_stranger(), list(true));
    let both = [Some(BRAUM.into()), Some(AMUMU.into())];
    names(&mut u, 0, 0, &[]);
    assert_eq!(
        fitted(&mut u, (100, 500), &units, (&list, 0), 2)[1],
        None,
        "not at once"
    );
    assert_eq!(fitted(&mut u, (600, 1_500), &units, (&list, 0), 2), both);
    // It keeps the name on the bench, where the list says nothing of it.
    let benched = [units[0].clone(), unit(BENCH, 1, 1, Says::Stranger)];
    assert_eq!(names(&mut u, 1_600, 1_800, &benched), both);
}

#[test]
fn the_list_names_a_unit_at_once_as_the_board_comes_into_sight() {
    let (mut u, units, list) = (Units::default(), braum_and_a_stranger(), list(true));
    let both = [Some(BRAUM.into()), Some(AMUMU.into())];
    names(&mut u, 0, 0, &[]);
    assert_eq!(
        fitted(&mut u, (40_000, 40_000), &units, (&list, 40_000), 2),
        both
    );
}

#[test]
fn a_list_that_denies_a_name_it_gave_names_the_unit_anew() {
    // Read wrong at first: Country is Alistar's alone, as Emo is Amumu's.
    let (mut u, units, wrong) = (Units::default(), braum_and_a_stranger(), list(true));
    let named = fitted(&mut u, (0, 1_500), &units, (&wrong, 0), 2);
    assert_eq!(named[1].as_deref(), Some(AMUMU));
    let mut right = wrong.clone();
    right.rows[0].name = Some("Country".into());
    let named = fitted(&mut u, (1_600, 2_100), &units, (&right, 1_600), 2);
    assert_eq!(named, [Some(BRAUM.into()), None], "not at once");
    let named = fitted(&mut u, (2_200, 3_100), &units, (&right, 1_600), 2);
    assert_eq!(named, [Some(BRAUM.into()), Some("DA_Alistar19".into())]);
}

#[test]
fn a_name_new_from_the_list_has_the_board_read_again() {
    let (mut u, units, list) = (Units::default(), braum_and_a_stranger(), list(true));
    names(&mut u, 9_900, 9_900, &[]);
    let mut again = |t| {
        let mut read = board(t, &units);
        u.board(&mut read);
        let beside = Beside {
            list: &list,
            changed_ms: 10_000,
        };
        u.fit(&mut read, Some(beside), Some(2))
    };
    assert!(again(10_000));
    assert!(again(10_100), "between two looks at the list too");
    again(11_000);
    assert!(!again(11_100), "it has its name");
}

#[test]
fn a_buy_has_the_board_read_until_it_lands_or_doesnt() {
    let mut u = Units::default();
    names(&mut u, 0, 1_000, &[]);
    let again = |u: &mut Units, t| u.board(&mut board(t, &[]));
    assert!(!again(&mut u, 1_050));
    buy_jinx(&mut u, 1_100);
    assert!(again(&mut u, 1_300));
    // Nothing came of it.
    for t in (1_400..20_000).step_by(100) {
        again(&mut u, t);
    }
    assert!(!again(&mut u, 20_000));
}

#[test]
fn only_one_unit_is_the_summon() {
    const IDOL: &str = "TFT19_Demonvision_InfernalIdol";
    let at = |column| Spot::Hex { row: 0, column };
    let behind = like(IDOL, 0.8, unit(at(3), 1, 1, is(IDOL)));
    let units = [behind, unit(at(4), 1, 0, is(IDOL))];
    let mut u = Units::default();
    let named = names(&mut u, 0, 3_000, &units[..1]);
    assert_eq!(named, id(IDOL), "alone, it's taken for one");
    let named = names(&mut u, 3_100, 3_100, &units);
    assert_eq!(named, [None, Some(IDOL.into())]);
}

#[test]
fn a_board_the_list_hasnt_caught_up_with_is_read_again() {
    let (mut u, units, before) = (Units::default(), braum_and_a_stranger(), list(false));
    fitted(&mut u, (0, 1_000), &units[..1], (&before, 0), 1);
    let mut read = board(1_100, &units);
    u.board(&mut read);
    let beside = Beside {
        list: &before,
        changed_ms: 0,
    };
    assert!(u.fit(&mut read, Some(beside), Some(1)));
}

#[test]
fn the_list_names_a_unit_that_no_look_ever_showed() {
    let (mut u, mut units) = (Units::default(), braum_and_a_stranger());
    units[1].look = None;
    let named = fitted(&mut u, (10_000, 12_000), &units, (&list(true), 10_000), 2);
    assert_eq!(named[1].as_deref(), Some(AMUMU));
}

#[test]
fn a_unit_being_dragged_isnt_in_the_list_yet() {
    let (mut u, units, before) = (Units::default(), braum_and_a_stranger(), list(false));
    fitted(&mut u, (0, 1_000), &units[..1], (&before, 0), 1);
    // Held over the board for a while, then put down.
    let named = fitted(&mut u, (1_100, 6_000), &units, (&before, 0), 1);
    assert_eq!(named[1], None);
    let named = fitted(&mut u, (6_100, 7_500), &units, (&list(true), 6_100), 1);
    assert_eq!(named[1].as_deref(), Some(AMUMU));
}

/// It stands there besides the team, so it doesn't make up for a champion out of sight.
#[test]
fn a_training_dummy_is_named_and_takes_no_team_slot() {
    const DUMMY: &str = "DA_TrainingDummy";
    let mut units = braum_and_a_stranger().to_vec();
    units.push(unit(Spot::Hex { row: 0, column: 3 }, 1, 5, is(DUMMY)));
    let (mut u, list) = (Units::default(), list(true));
    let named = fitted(&mut u, (10_000, 12_000), &units, (&list, 10_000), 2);
    assert_eq!(named[1..], [Some(AMUMU.into()), Some(DUMMY.into())]);
    let named = fitted(&mut Units::default(), (0, 3_000), &units, (&list, 0), 3);
    assert_eq!(named[1..], [None, Some(DUMMY.into())]);
}

#[test]
fn with_a_unit_out_of_sight_the_list_names_no_one() {
    let (mut u, units, list) = (Units::default(), braum_and_a_stranger(), list(true));
    assert_eq!(fitted(&mut u, (0, 3_000), &units, (&list, 0), 3)[1], None);
}

#[test]
fn a_dummy_larger_than_any_should_be_is_the_towers() {
    let named = |says: &str, size: u16| {
        let unit = unit(HEX, 1, 0, is(says));
        names(
            &mut Units::default(),
            0,
            1_000,
            &[BoardUnit { size, ..unit }],
        )
    };
    const DUMMY: &str = "DA_TrainingDummy";
    assert_eq!(named(DUMMY, USUAL_SIZE), id(DUMMY));
    assert_eq!(named(DUMMY, 175), id(TOWER));
    assert_eq!(named(JINX, 175), id(JINX));
}
