//! Frames through the ingress, from pixels to the regions let through. Each is put together from
//! real cuts (`buddy_cases`), the game's own pixels, where they were cut, on plain scenery.

use buddy_gamestate::cut::Seen;
use buddy_gamestate::gate::Scene;
use buddy_gamestate::layout::{BOARD, PLAYER_LIST, Screen, player_row};
use buddy_gamestate::state::Stage;
use buddy_gamestate::{Cut, Ingress, Region};
use image::{Rgba, RgbaImage, imageops};

/// Player lists while planning, and while the fights are on.
const PLANNING: &str = "players/1798048337476";
const FIGHTING: &str = "players/1798049004188";
/// Its HUD, and the gold's, are 88 left of the window's centre.
const SHOP: &str = "shop/1797993395374";
const GOLD: &str = "gold/1797993407569";

const SCENERY: Rgba<u8> = Rgba([90, 120, 110, 255]);
/// How far left the row of the player being watched moves.
const WATCHED_BY: u32 = 25;
/// Long enough for the board to have settled.
const LATER: u64 = 10_000;

/// `None` without the screenshots.
fn case(name: &str) -> Option<Cut> {
    let png = buddy_cases::dir("cases")?.join(format!("{name}.png"));
    Some(Cut::load(&png).expect("a case").0)
}

fn frame_of(cases: &[&str]) -> Option<RgbaImage> {
    let mut frame = RgbaImage::from_pixel(3440, 1440, SCENERY);
    for name in cases {
        let cut = case(name)?;
        imageops::replace(&mut frame, &cut.image, cut.meta.x.into(), cut.meta.y.into());
    }
    Some(frame)
}

fn home() -> Option<RgbaImage> {
    frame_of(&[PLANNING, SHOP, GOLD])
}

/// The frame's scene and the regions cut from it, when first seen and once it has settled.
fn seen(frame: &RgbaImage) -> [(Scene, Vec<Region>); 2] {
    let mut ingress = Ingress::new();
    [0, LATER].map(|t_ms| {
        let round = Some(Stage { stage: 3, round: 5 });
        let due = ingress.due(frame, t_ms);
        let (verdict, cuts) = ingress.admit(due, round, |_| true);
        (verdict.scene, cuts.iter().map(Seen::region).collect())
    })
}

/// Every region but these, and those that aren't always up.
fn all_but(closed: &[Region]) -> Vec<Region> {
    let open = |r: &Region| !Region::PASSING.contains(r) && !closed.contains(r);
    Region::ALL.into_iter().filter(open).collect()
}

#[test]
fn at_home_everything_opens_the_board_once_it_has_settled() {
    let Some(frame) = home() else { return };
    let [at_first, later] = seen(&frame);
    assert_eq!(at_first, (Scene::Home, all_but(&[Region::Board])));
    assert_eq!(later, (Scene::Home, all_but(&[])));
}

#[test]
fn a_dimmed_frame_gives_nothing() {
    let Some(mut frame) = home() else { return };
    for p in frame.pixels_mut() {
        p.0 = [p[0] / 2, p[1] / 2, p[2] / 2, 255];
    }
    let [_, later] = seen(&frame);
    assert_eq!(later, (Scene::Dimmed, Vec::new()));
}

#[test]
fn a_row_out_of_line_is_another_players_board() {
    let Some(mut frame) = home() else { return };
    let screen = Screen::new(frame.width(), frame.height());
    let list = PLAYER_LIST.px(&screen);
    // Not the local player's, the third.
    let row = player_row(1).px(&screen);
    let strip = imageops::crop_imm(&frame, list.x, row.y, list.w, row.h).to_image();
    let plain = RgbaImage::from_pixel(list.w, row.h, SCENERY);
    imageops::replace(&mut frame, &plain, list.x.into(), row.y.into());
    let x = list.x - WATCHED_BY;
    imageops::replace(&mut frame, &strip, x.into(), row.y.into());
    let [_, later] = seen(&frame);
    let closed = [Region::Board, Region::Traits, Region::Augments];
    assert_eq!(later, (Scene::Away, all_but(&closed)));
}

#[test]
fn a_fights_badges_close_the_board_its_traits_and_the_augments() {
    let Some(frame) = frame_of(&[FIGHTING, SHOP, GOLD]) else {
        return;
    };
    let [_, later] = seen(&frame);
    let closed = [Region::Board, Region::Traits, Region::Augments];
    assert_eq!(later, (Scene::Fight, all_but(&closed)));
}

#[test]
fn a_panel_closes_only_the_board() {
    let Some(mut frame) = home() else { return };
    let board = BOARD.px(&Screen::new(frame.width(), frame.height()));
    let panel = RgbaImage::from_pixel(500, 200, Rgba([8, 18, 22, 255]));
    let (x, y) = (board.x + 400, board.y + 300);
    imageops::replace(&mut frame, &panel, x.into(), y.into());
    let [_, later] = seen(&frame);
    assert_eq!(later, (Scene::Home, all_but(&[Region::Board])));
}

#[test]
fn the_regions_over_the_shop_are_cut_where_the_shop_is() {
    let (Some(gold), Some(home), Some(shopless)) =
        (case(GOLD), home(), frame_of(&[PLANNING, GOLD]))
    else {
        return;
    };
    let mut ingress = Ingress::new();
    let mut cut = |frame: &RgbaImage, t_ms| {
        let due = ingress.due(frame, t_ms);
        let (_, cuts) = ingress.admit(due, None, |_| true);
        cuts.iter()
            .find(|c| c.region() == Region::Gold)
            .map(Seen::cut)
    };
    let found = cut(&home, 0).expect("a gold cut");
    assert_eq!((found.meta.x, found.meta.y), (gold.meta.x, gold.meta.y));
    assert!(found.image == gold.image);
    // With no shop to go by, the HUD is where it was.
    let without = cut(&shopless, 1_000).expect("a gold cut");
    assert_eq!(without.meta.x, gold.meta.x);
}
