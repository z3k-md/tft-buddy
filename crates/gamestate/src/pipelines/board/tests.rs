use std::sync::Arc;

use buddy_set::TOWER;
use buddy_vision::ocr::TextReader;
use image::Rgba;

use super::hexes::Hex;
use super::paint::{self, board, unit, with_monster};
use super::*;
use crate::layout::Px;
use crate::replay::{Moment, Replay};
use crate::state::{BoardRead, Spot, Stage};
use crate::testing::Says;

const FULL: [(Hex, u8); 3] = [(Hex::at(0, 3), 2), (Hex::at(1, 0), 1), (Hex::at(3, 6), 3)];

fn at(mut cut: Cut, t_ms: u64) -> Cut {
    cut.meta.t_ms = t_ms;
    cut
}

fn phase_in(cut: &Cut, round: RoundKind) -> Phase {
    inspect(cut, round).phase()
}

fn planning_board(shown: Shown) -> BoardRead {
    shown.board().expect("a planning board")
}

#[test]
fn a_planning_board_reads_its_units_places_and_stars() {
    let cut = board(&FULL, &[(0, 1), (8, 2)]);
    let b = planning_board(inspect(&cut, RoundKind::Unknown));
    let got = b.units.iter().map(|u| (u.spot.to_string(), u.star));
    let units = [
        ("A4", 2),
        ("B1", 1),
        ("D7", 3),
        ("bench1", 1),
        ("bench9", 2),
    ];
    assert!(got.eq(units.map(|(spot, star)| (spot.to_string(), Some(star)))));
    assert!(!b.enemies);
    for u in &b.units {
        assert!(u.body.y >= u.bar.y.saturating_sub(10) && u.body.h > u.bar.h);
    }
}

#[test]
fn one_unit_may_stand_taller_than_any_champion() {
    let Some(sight) = buddy_cases::dir("sight") else {
        return;
    };
    let with_tall = |feet: &[f32], who: &str| {
        let mut cut = board(&[(Hex::at(0, 5), 1)], &[]);
        for (c, above) in feet.iter().enumerate() {
            let (x, feet) = Hex::at(1, c + 1).feet();
            let feet = feet - above;
            let bar = Px {
                x: (1720.0 + x - 71.0) as u32,
                y: (feet - bars::TO_FEET) as u32 - 2,
                w: bars::WIDTH as u32,
                h: 9,
            };
            let times = (1.0 + above / 200.0).max(1.0);
            paint::model(&mut cut, bar, &sight, who, times);
            unit(&mut cut, (x, feet), 1);
        }
        // The monsters of a PvE round wait on the far half.
        let b = inspect(&with_monster(cut), RoundKind::Pve).board()?;
        assert_eq!(b.units.len(), feet.len() + 1);
        let tall = b.units.iter().map(|u| u.spot.to_string());
        Some(tall.filter(|s| s != "A6").collect::<Vec<_>>().join(" "))
    };
    let dummy = |feet: &[f32]| with_tall(feet, "DA_TrainingDummy");
    assert_eq!(dummy(&[60.0]).as_deref(), Some("B2"));
    assert_eq!(dummy(&[160.0]).as_deref(), Some("B2"));
    assert_eq!(dummy(&[225.0]).as_deref(), Some("B2"));
    // A champion there is a survivor, standing where the fight left it, and so is one of two.
    assert_eq!(with_tall(&[120.0], "DA_Taric19"), None);
    assert_eq!(dummy(&[160.0, 150.0]), None);
}

#[test]
fn a_unit_in_the_hand_is_no_survivor_of_a_fight() {
    let beyond_the_middle = hexes::MIDLINE - 120.0;
    for (feet, without_a_hand) in [
        (Hex::at(1, 3).feet().1, NotPlanning::OffHex),
        (beyond_the_middle, NotPlanning::Fighting),
    ] {
        let mut cut = with_monster(board(&[(Hex::at(0, 5), 1)], &[(0, 1)]));
        let held_at = Hex::at(1, 3).feet().0 + 40.0;
        unit(&mut cut, (held_at, feet), 1);
        assert_eq!(phase_in(&cut, RoundKind::Pve), Phase::Not(without_a_hand));
        paint::outlined_hexes(&mut cut);
        let read = planning_board(inspect(&cut, RoundKind::Pve));
        assert!(read.dragging);
        assert_eq!(read.units.len(), 3);
        let in_hand = &read.units[read.in_hand.expect("the one off its hex")];
        assert!(in_hand.bar.x.abs_diff((1720.0 + held_at) as u32 - 71) <= 1);
        // There's one hand.
        unit(&mut cut, (Hex::at(1, 1).feet().0 + 40.0, feet), 1);
        assert_eq!(phase_in(&cut, RoundKind::Pve), Phase::Not(without_a_hand));
    }
    let still = inspect(&board(&[(Hex::at(0, 5), 1)], &[]), RoundKind::Pve);
    assert!(!planning_board(still).dragging);
}

/// Puts a unit in the player's hand, over the one on `hex`, with its outline beginning this far under
/// the top of its bar.
fn hold_over(cut: &mut Cut, hex: Hex, begins: f32) {
    let (x, feet) = hex.feet();
    let (x, feet) = (x + 20.0, feet - 40.0);
    unit(cut, (x, feet), 1);
    paint::outlined_hexes(cut);
    let outlined = Px {
        x: (1720.0 + x - 40.0) as u32,
        y: (feet - bars::TO_FEET + begins) as u32,
        w: 80,
        h: 110,
    };
    paint::outline(cut, outlined);
}

#[test]
fn the_outline_tells_which_of_two_is_in_the_hand() {
    let upper = |begins: f32| {
        let mut cut = board(&[(Hex::at(2, 2), 1)], &[]);
        hold_over(&mut cut, Hex::at(2, 2), begins);
        let read = planning_board(inspect(&cut, RoundKind::Unknown));
        let in_hand = read.in_hand.map(|u| read.units[u].bar.y);
        let highest = read.units.iter().map(|u| u.bar.y).min();
        assert_eq!(read.units.len(), 2);
        assert!(in_hand.is_none() || in_hand == highest);
        in_hand.is_some()
    };
    assert!(upper(20.0));
    assert!(!upper(60.0), "it may be the lower one's");
}

#[test]
fn nothing_on_the_board_or_a_hurt_unit_is_no_planning_board() {
    let empty = phase_in(&board(&[], &[]), RoundKind::Pvp);
    assert_eq!(empty, Phase::Not(NotPlanning::NoUnits));
    let mut hurt = board(&[(Hex::at(0, 3), 2)], &[]);
    paint::hurt_unit(&mut hurt, Hex::at(1, 2));
    // Whatever the round, and though red bars alone would say less.
    for cut in [hurt.clone(), with_monster(hurt)] {
        for round in [RoundKind::Pve, RoundKind::Pvp, RoundKind::Unknown] {
            assert_eq!(phase_in(&cut, round), Phase::Not(NotPlanning::Hurt));
        }
    }
}

#[test]
fn a_dimmed_frame_is_dark_though_its_bars_shine() {
    let mut cut = board(&[], &[(1, 1), (2, 1), (3, 1)]);
    for p in cut.image.pixels_mut().filter(|p| **p == paint::FLOOR) {
        *p = Rgba([25, 22, 30, 255]);
    }
    let phase = phase_in(&cut, RoundKind::Pvp);
    assert_eq!(phase, Phase::Not(NotPlanning::Dark));
}

#[test]
fn a_thin_green_fill_with_no_emblem_is_scenery() {
    let mut cut = board(&[], &[]);
    // A carousel's green: 3 tall, nothing bright before it, the dark frame above.
    let (x, y) = (800, 300);
    let (dark, green) = (Rgba([18, 24, 40, 255]), Rgba([40, 205, 45, 255]));
    paint::rect(&mut cut.image, x - 4, y - 3, x + 30, y - 1, dark);
    paint::rect(&mut cut.image, x, y, x + 24, y + 2, green);
    let phase = phase_in(&cut, RoundKind::Pvp);
    assert_eq!(phase, Phase::Not(NotPlanning::NoUnits));
}

#[test]
fn models_on_the_bench_with_no_bar_over_them_mean_a_fight() {
    let Some(sight) = buddy_cases::dir("sight") else {
        return;
    };
    let slot = bench::usual_x(4);
    let mut cut = board(&FULL, &[]);
    // The middle of a benched model's top.
    let model = ((1720.0 + slot) as u32 - cut.meta.x, 985 - cut.meta.y);
    let is_planning = |cut: &Cut| phase_in(cut, RoundKind::Pvp) == Phase::Planning;
    assert!(is_planning(&cut), "an empty bench");
    // A little legend sits there, or an item anvil.
    let mut other = cut.clone();
    for (dx, dy) in (0..70).flat_map(|dx| (0..80).map(move |dy| (dx, dy))) {
        let v = if (dx / 2 + dy / 2) % 2 == 0 { 30 } else { 200 };
        let pixel = Rgba([v, v / 2, v / 3, 255]);
        let (x, y) = (model.0 - 35 + dx, model.1 + dy);
        other.image.put_pixel(x, y, pixel);
    }
    assert!(is_planning(&other), "no champion");
    let bar = bench::bar_over(slot, &cut);
    paint::model(&mut cut, bar, &sight, "DA_Leona19", 1.0);
    let phase = phase_in(&cut, RoundKind::Pvp);
    assert_eq!(phase, Phase::Not(NotPlanning::BenchHidden));
    // A panel over the slot: whatever it covers says nothing.
    let mut panel = cut.clone();
    let (x, y, shade) = (model.0 - 40, model.1, Rgba([8, 18, 22, 255]));
    paint::rect(&mut panel.image, x, y, x + 79, y + 59, shade);
    assert!(is_planning(&panel), "under a panel");
    // The same model with a bar over it: the bench is shown, so planning.
    unit(&mut cut, (slot, bench::FEET_Y), 1);
    assert!(is_planning(&cut));
}

#[test]
fn red_bars_are_read_by_the_round_the_state_shows() {
    let state = |stage: Option<(u8, u8)>, seen_ms: u64| {
        let mut s = GameState::default();
        let stage = stage.map(|(stage, round)| Stage { stage, round }.into());
        s.apply(Reading::Stage { stage }, seen_ms);
        s.lanes.entry(Region::Stage).or_default().seen_ms = seen_ms;
        s
    };
    let read = |p: &mut BoardPipeline, t: u64| {
        let cut = at(with_monster(board(&FULL[..2], &[])), t);
        match p.read(&cut) {
            Reading::Board { board, phase, .. } => (board.is_some(), phase),
            r => panic!("{r:?}"),
        }
    };
    let mut p = BoardPipeline::default();
    // Stage 1: no round read yet this match.
    p.see(&state(None, 1_000));
    assert_eq!(read(&mut p, 1_500), (true, Phase::Planning));
    // A stage 1 round read, then the bar covered: still stage 1.
    p.see(&state(Some((1, 3)), 1_600));
    assert_eq!(read(&mut p, 1_700), (true, Phase::Planning));
    p.see(&state(None, 1_800));
    assert_eq!(read(&mut p, 1_900), (true, Phase::Planning));
    p.see(&state(Some((3, 7)), 2_000));
    assert_eq!(read(&mut p, 2_500), (true, Phase::Planning));
    p.see(&state(Some((4, 1)), 3_000));
    let fight = Phase::Not(NotPlanning::PvpFight);
    assert_eq!(read(&mut p, 3_500), (false, fight));
    // The round bar covered after a round was read: neither read nor dropped.
    p.see(&state(None, 4_000));
    assert_eq!(read(&mut p, 4_500), (false, Phase::Unsure));
    // A new match is stage 1 again, but only for its first minutes: a lane that never reads
    // the round bar doesn't make the whole match stage 1.
    p.new_match();
    p.see(&state(None, 5_000));
    assert_eq!(read(&mut p, 5_500).1, Phase::Planning);
    let late = 5_500 + 6 * 60_000 + 1;
    p.see(&state(None, late));
    assert_eq!(read(&mut p, late).1, Phase::Unsure);
}

/// The cut with the player's nameplate over the bar of whoever is on `hex`.
fn plated(mut cut: Cut, hex: Hex) -> Cut {
    let (x, feet) = hex.feet();
    let (x, y) = cut.at((x, feet - bars::TO_FEET));
    paint::plate(&mut cut.image, x as u32 - 80, y as u32 - 12, 1.0);
    cut
}

#[test]
fn a_bench_said_to_be_elsewhere_stays_there_through_a_reset() {
    let mut cut = paint::floor((3440, 1440));
    unit(&mut cut, (-645.0, bench::FEET_Y), 1);
    let slot = |p: &mut BoardPipeline| {
        let read = planning_board(p.read_in(&cut, RoundKind::Pvp));
        read.units[0].spot
    };
    assert_eq!(slot(&mut BoardPipeline::default()), Spot::Bench(1));
    let mut p = BoardPipeline::with_bench(-645.0);
    assert_eq!(slot(&mut p), Spot::Bench(0));
    p.reset();
    assert_eq!(slot(&mut p), Spot::Bench(0));
}

#[test]
fn a_unit_whose_bar_is_under_the_players_nameplate_is_still_there() {
    let hidden = Hex::at(1, 2);
    let others = [(Hex::at(0, 3), 2), (Hex::at(3, 6), 1)];
    let all = [others[0], others[1], (hidden, 2)];
    let plated = |cut: Cut| plated(cut, hidden);
    let units =
        |p: &mut BoardPipeline, cut: Cut| planning_board(p.read_in(&cut, RoundKind::Pvp)).units;
    let spots = |p: &mut BoardPipeline, cut: Cut| {
        let units = units(p, cut);
        units.iter().map(|u| u.spot).collect::<Vec<_>>()
    };
    let mut p = BoardPipeline::default();
    let before = spots(&mut p, board(&all, &[]));
    assert_eq!(before.len(), 3);
    // For as long as it's there, and not looked at.
    for _ in 0..2 {
        let units = units(&mut p, plated(board(&others, &[])));
        assert!(units.iter().map(|u| u.spot).eq(before.iter().copied()));
        assert_eq!(units.iter().filter(|u| u.look.is_none()).count(), 1);
    }
    // One like it on the bench may be it.
    let benched = plated(board(&others, &[(4, 2)]));
    assert!(!spots(&mut p, benched).contains(&hidden.spot()));
    // Nor is it where it was in a window of another size.
    let mut wider = board(&all, &[]);
    wider.meta.frame_width += 2;
    assert_eq!(spots(&mut p, wider).len(), 3);
    assert_eq!(spots(&mut p, plated(board(&others, &[]))).len(), 2);
    // With nothing over it, it's gone.
    assert_eq!(spots(&mut p, board(&all, &[])).len(), 3);
    assert_eq!(spots(&mut p, board(&others, &[])).len(), 2);
}

#[test]
fn the_one_in_the_hand_is_told_from_one_under_the_nameplate() {
    let (first, under, from) = (Hex::at(0, 3), Hex::at(2, 2), Hex::at(3, 6));
    let mut p = BoardPipeline::default();
    let before = board(&[(first, 1), (under, 1), (from, 1)], &[]);
    planning_board(p.read_in(&before, RoundKind::Unknown));
    let mut cut = board(&[(under, 1)], &[]);
    hold_over(&mut cut, under, 20.0);
    let read = planning_board(p.read_in(&plated(cut, first), RoundKind::Unknown));
    let spots = [first, under, under].map(Hex::spot);
    assert!(read.units.iter().map(|u| u.spot).eq(spots));
    assert_eq!(read.in_hand, Some(1));
}

#[test]
fn after_a_fight_the_board_waits_for_its_fallen_to_come_back() {
    let read = |p: &mut BoardPipeline, cut: &Cut, t: u64| {
        p.read_in(&at(cut.clone(), t), RoundKind::Pvp).phase()
    };
    let full = board(&FULL, &[(0, 1)]);
    let mut fight = board(&FULL[2..], &[]);
    paint::hurt_unit(&mut fight, Hex::at(0, 3));
    let survivor = board(&FULL[2..], &[]);
    let mut p = BoardPipeline::default();
    assert_eq!(read(&mut p, &full, 1_000), Phase::Planning);
    assert!(read(&mut p, &fight, 10_000).is_fight());
    // One survivor, unhurt and on its hex: not the board.
    assert_eq!(read(&mut p, &survivor, 15_000), Phase::Held);
    // The next round brings everyone back.
    assert_eq!(read(&mut p, &full, 16_000), Phase::Planning);
    // And then the board may shrink again, as units are benched or sold.
    assert_eq!(read(&mut p, &survivor, 17_000), Phase::Planning);

    // A fight seen by mistake holds the board only so long.
    let mut p = BoardPipeline::default();
    assert_eq!(read(&mut p, &full, 0), Phase::Planning);
    assert!(read(&mut p, &fight, 1_000).is_fight());
    assert_eq!(read(&mut p, &survivor, 10_999), Phase::Held);
    assert_eq!(read(&mut p, &survivor, 11_000), Phase::Planning);
}

#[test]
fn a_board_not_read_changes_nothing_remembered() {
    let survivor = board(&FULL[..1], &[]);
    let unsure = |p: &mut BoardPipeline| {
        planning_board(p.read_in(&board(&FULL, &[]), RoundKind::Pvp));
        // Red bars in an unknown round, which may be a fight's.
        let cut = with_monster(survivor.clone());
        assert_eq!(p.read_in(&cut, RoundKind::Unknown), Shown::Unsure);
    };
    // It holds nothing back.
    let mut p = BoardPipeline::default();
    unsure(&mut p);
    assert_eq!(
        p.read_in(&survivor, RoundKind::Pvp).phase(),
        Phase::Planning
    );
    // Its units aren't the ones to wait for after a fight.
    let mut p = BoardPipeline::default();
    unsure(&mut p);
    let mut fight = survivor.clone();
    paint::hurt_unit(&mut fight, Hex::at(1, 0));
    assert!(p.read_in(&fight, RoundKind::Pvp).phase().is_fight());
    assert_eq!(p.read_in(&survivor, RoundKind::Pvp).phase(), Phase::Held);
}

/// Read, saved and read back: in the state's board and among the units followed.
#[test]
fn the_towers_dummy_has_one_name_live_and_replayed() {
    let Some(sight) = buddy_cases::dir("sight") else {
        return;
    };
    let mut cut = board(&[(Hex::at(0, 5), 1)], &[]);
    let (x, feet) = Hex::at(1, 2).feet();
    let feet = feet - 160.0;
    let bar = Px {
        x: (1720.0 + x - 71.0) as u32,
        y: (feet - bars::TO_FEET) as u32 - 2,
        w: bars::WIDTH as u32,
        h: 9,
    };
    paint::model(&mut cut, bar, &sight, "DA_TrainingDummy", 1.8);
    unit(&mut cut, (x, feet), 1);

    let dir = std::env::temp_dir().join(format!("buddy-tower-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    cut.save(&dir.join("1000"), Default::default()).unwrap();
    let (mut lines, mut pictures, mut live) = (Vec::new(), Vec::new(), Vec::new());
    let ocr: Arc<dyn TextReader> = Arc::new(Says(""));
    let files = Replay::files(&dir).unwrap();
    let read = Replay::new(&ocr).read(&files, |moment| {
        moment.save(&mut lines, &mut pictures)?;
        live.push(moment);
        Ok(())
    });
    let _ = std::fs::remove_dir_all(&dir);
    read.unwrap();
    let saved = Moment::saved(&lines[..], &pictures[..]).collect::<Result<Vec<_>, _>>();
    for moments in [live, saved.unwrap()] {
        let mut state = GameState::default();
        moments[0].show(&mut state, |r| Some(r.clone()));
        let on_board = state.board.value.iter().flat_map(|b| &b.units);
        let on_board: Vec<_> = on_board.map(|u| (u.spot, u.unit_id.clone())).collect();
        let followed: Vec<_> = state.followed().map(|u| (u.spot, u.name)).collect();
        let dummy = (Hex::at(1, 2).spot(), Some(TOWER.to_owned()));
        assert!(on_board.contains(&dummy), "{on_board:?}");
        assert!(followed.contains(&dummy), "{followed:?}");
    }
}
