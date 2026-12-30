//! A cut: one region's crop of one frame, as the ingress hands it to that region's pipeline.

use std::fs;
use std::path::{Path, PathBuf};

use buddy_vision::{Frame, wide};
use image::{RgbaImage, imageops};
use serde::{Deserialize, Serialize};

use crate::layout::{self, Px, Screen, Spot};

/// A part of the screen with a pipeline of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Region {
    /// The stage and round in the bar at the top, "2-1".
    Stage,
    /// The phase timer in the bar at the top.
    Timer,
    /// "Lvl. 3" over the shop.
    Level,
    /// The XP toward the next level over the shop, "2/6".
    Xp,
    Gold,
    Streak,
    /// The shop's five cards.
    Shop,
    /// The player list down the right edge: every player's place and HP.
    Players,
    /// The player's board and bench.
    Board,
    /// The active and started traits down the left edge.
    Traits,
    /// The player's augments, over the item bench left of their board.
    Augments,
    /// The loading screen's cards, a player's name on each. Cut only while it's on screen.
    Loading,
    /// A trait's tooltip beside the trait list. Cut only while one is open, as are the next two.
    TraitTip,
    /// A trait's tooltip beside the panel of a unit.
    UnitTip,
    /// The top of the panel a right-click on a unit opens: its traits and name.
    UnitPanel,
}

impl Region {
    pub const ALL: [Region; 15] = [
        Region::Stage,
        Region::Timer,
        Region::Level,
        Region::Xp,
        Region::Gold,
        Region::Streak,
        Region::Shop,
        Region::Players,
        Region::Board,
        Region::Traits,
        Region::Augments,
        Region::Loading,
        Region::TraitTip,
        Region::UnitTip,
        Region::UnitPanel,
    ];

    /// Stable: it names the region's case and dataset folders.
    pub fn name(self) -> &'static str {
        match self {
            Region::Stage => "stage",
            Region::Timer => "timer",
            Region::Level => "level",
            Region::Xp => "xp",
            Region::Gold => "gold",
            Region::Streak => "streak",
            Region::Shop => "shop",
            Region::Players => "players",
            Region::Board => "board",
            Region::Traits => "traits",
            Region::Augments => "augments",
            Region::Loading => "loading",
            Region::TraitTip => "trait_tip",
            Region::UnitTip => "unit_tip",
            Region::UnitPanel => "unit_panel",
        }
    }

    /// The regions that are only now and then on screen, and cut only then
    /// ([`crate::pipelines::shown`]).
    pub const PASSING: [Region; 4] = [
        Region::Loading,
        Region::TraitTip,
        Region::UnitTip,
        Region::UnitPanel,
    ];

    /// The regions no feature uses what's read in: only dev builds show it. They're read when asked
    /// for ([`crate::hub::Lanes::extras`]).
    pub const EXTRAS: [Region; 5] = [
        Region::Timer,
        Region::Xp,
        Region::Gold,
        Region::Streak,
        Region::Augments,
    ];

    /// The regions that move with the bottom HUD.
    pub const ON_HUD: [Region; 4] = [Region::Level, Region::Xp, Region::Gold, Region::Streak];

    /// Regions no longer read, whose cuts may still lie in an older dataset: walks over it skip
    /// their folders. The shop odds follow from the level ([`crate::odds`]).
    pub const RETIRED: [&str; 1] = ["odds"];

    /// Where the region is on a frame.
    pub fn px(self, screen: &Screen) -> Px {
        let spot = match self {
            Region::Stage => layout::STAGE,
            Region::Timer => layout::TIMER,
            Region::Level => layout::LEVEL,
            Region::Xp => layout::XP,
            Region::Gold => layout::GOLD,
            Region::Streak => layout::STREAK,
            Region::Players => layout::PLAYER_LIST,
            Region::Board => layout::BOARD,
            Region::Traits => layout::TRAITS,
            Region::Augments => layout::AUGMENTS,
            Region::Loading => layout::LOADING,
            Region::TraitTip => layout::TRAIT_TIP,
            Region::UnitTip => layout::UNIT_TIP,
            Region::UnitPanel => layout::UNIT_PANEL,
            // The full-width band the shop reader is built around.
            Region::Shop => {
                let rows = buddy_vision::shop::rows(screen.width, screen.height);
                return Px {
                    x: 0,
                    y: rows.start,
                    w: screen.width,
                    h: rows.end - rows.start,
                };
            }
        };
        spot.px(screen)
    }
}

/// Where a cut came from: enough to place spots in it, and to save and reload it as a case.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CutMeta {
    pub region: Region,
    /// When the frame was captured, Unix ms.
    pub t_ms: u64,
    /// The whole frame's size.
    pub frame_width: u32,
    pub frame_height: u32,
    /// The bottom HUD's offset in that frame, reference units.
    pub hud_dx: f32,
    /// The crop's top-left corner in the frame.
    pub x: u32,
    pub y: u32,
}

#[derive(Debug, Clone)]
pub struct Cut {
    pub image: RgbaImage,
    pub meta: CutMeta,
}

impl Cut {
    pub fn region(&self) -> Region {
        self.meta.region
    }

    /// The frame this was cut from, as a [`Screen`].
    pub fn screen(&self) -> Screen {
        Screen::new(self.meta.frame_width, self.meta.frame_height).with_hud(self.meta.hud_dx)
    }

    /// A layout spot in this crop's own pixels, clipped to it.
    pub fn spot(&self, spot: Spot) -> Px {
        let p = spot.px(&self.screen());
        let (cx, cy) = (self.meta.x, self.meta.y);
        let (cw, ch) = self.image.dimensions();
        let (cx1, cy1) = (cx.saturating_add(cw), cy.saturating_add(ch));
        let x0 = p.x.clamp(cx, cx1) - cx;
        let y0 = p.y.clamp(cy, cy1) - cy;
        let x1 = p.x.saturating_add(p.w).clamp(cx, cx1) - cx;
        let y1 = p.y.saturating_add(p.h).clamp(cy, cy1) - cy;
        Px {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }

    /// A copy of part of the crop.
    pub fn crop(&self, r: Px) -> RgbaImage {
        crop(&self.image, r)
    }

    /// The crop in reference units: a pixel each.
    pub fn in_units(&self) -> RgbaImage {
        let u = self.screen().scale;
        if (u - 1.0).abs() < 0.001 {
            return self.image.clone();
        }
        let to = |v: u32| ((v as f32 / u).round() as u32).max(1);
        let (w, h) = (to(self.image.width()), to(self.image.height()));
        imageops::resize(&self.image, w, h, imageops::FilterType::CatmullRom)
    }

    /// A coarse fingerprint of the crop: the mean luma of each cell of a grid. Every pixel counts
    /// toward its cell, so a changed digit anywhere in the crop moves at least one cell. On the board,
    /// where a cell has room for a unit's head, every other row is plenty.
    pub fn fingerprint(&self) -> Vec<u8> {
        fingerprint(self.region(), (&self.image).into())
    }

    /// Saves the crop as `<path>.png` and its meta beside it as `<path>.json`, with `extra`
    /// fields (a case's expected reading, a collected cut's reading) merged into the JSON.
    ///
    /// Both are written under temporary names first and renamed into place, the PNG then the
    /// JSON, so a reader never finds half a file, and a JSON (what every reader starts from)
    /// always has its PNG. A failure leaves neither behind.
    pub fn save(&self, path: &Path, extra: serde_json::Value) -> Result<(), String> {
        let mut json = serde_json::json!({ "meta": self.meta });
        if let (Some(obj), serde_json::Value::Object(more)) = (json.as_object_mut(), extra) {
            obj.extend(more);
        }
        let text = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
        let (png, json) = (path.with_extension("png"), path.with_extension("json"));
        let (png_tmp, json_tmp) = (temp_name(&png), temp_name(&json));
        let written = self
            .image
            .save_with_format(&png_tmp, image::ImageFormat::Png)
            .map_err(|e| e.to_string())
            .and_then(|()| fs::write(&json_tmp, text).map_err(|e| e.to_string()))
            .and_then(|()| fs::rename(&png_tmp, &png).map_err(|e| e.to_string()))
            .and_then(|()| {
                fs::rename(&json_tmp, &json).map_err(|e| {
                    let _ = fs::remove_file(&png);
                    e.to_string()
                })
            });
        if written.is_err() {
            let _ = fs::remove_file(&png_tmp);
            let _ = fs::remove_file(&json_tmp);
        }
        written
    }

    /// Loads a cut saved by [`Cut::save`], with the JSON beside it. A cut whose meta doesn't fit
    /// its crop ([`CutMeta::check`]) is an error.
    pub fn load(path: &Path) -> Result<(Cut, serde_json::Value), String> {
        let image = image::open(path.with_extension("png"))
            .map_err(|e| e.to_string())?
            .to_rgba8();
        let text = fs::read_to_string(path.with_extension("json")).map_err(|e| e.to_string())?;
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let meta: CutMeta =
            serde_json::from_value(json["meta"].clone()).map_err(|e| e.to_string())?;
        meta.check(image.dimensions())?;
        Ok((Cut { image, meta }, json))
    }
}

/// How many cells of a [`Cut::fingerprint`] there are each way.
const GRID: u32 = 24;

fn fingerprint(region: Region, image: Frame<'_>) -> Vec<u8> {
    let apart = if region == Region::Board { 2 } else { 1 };
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let (gw, gh) = (GRID.min(w), GRID.min(h));
    // A pixel at x is in column x * gw / w of the grid: where each column starts, and the end.
    let starts = |cells: u32, side: u32| -> Vec<usize> {
        let start = |c: u32| (c * side).div_ceil(cells) as usize;
        (0..=cells).map(start).collect()
    };
    let (columns, rows) = (starts(gw, w), starts(gh, h));
    let mut print = Vec::with_capacity((gw * gh) as usize);
    for row in rows.windows(2) {
        let mut sums = vec![0u64; gw as usize];
        let counted = (row[0]..row[1]).step_by(apart);
        let lines = counted.len();
        for y in counted {
            add_lumas(&mut sums, &columns, image.row(y as u32));
        }
        let cells = sums.iter().zip(columns.windows(2));
        print.extend(cells.map(|(sum, column)| {
            let pixels = (column[1] - column[0]) * lines;
            (sum / pixels as u64) as u8
        }));
    }
    print
}

wide! {
    /// Adds a line's lumas to the sum of the column each is in: `columns` has where each starts,
    /// and the end.
    fn add_lumas(sums: &mut [u64], columns: &[usize], line: &[[u8; 4]]) {
        for (sum, column) in sums.iter_mut().zip(columns.windows(2)) {
            *sum += luma_sum(&line[column[0]..column[1]]);
        }
    }
}

/// The sum of some pixels' [`luma_fast`](crate::pixel::luma_fast). Whole words and no overflow
/// checks (a row's sum is far from one), so that the compiler does several pixels at once.
#[inline(always)]
fn luma_sum(pixels: &[[u8; 4]]) -> u64 {
    let luma = |p: &[u8; 4]| {
        let p = u32::from_le_bytes(*p);
        let red = (p & 0xff).wrapping_mul(77);
        let green = (p >> 8 & 0xff).wrapping_mul(150);
        let blue = (p >> 16 & 0xff).wrapping_mul(29);
        red.wrapping_add(green).wrapping_add(blue) >> 8
    };
    let sum = pixels.iter().fold(0u32, |sum, p| sum.wrapping_add(luma(p)));
    u64::from(sum)
}

/// A copy of part of an image, clipped to it.
pub(crate) fn crop(image: &RgbaImage, r: Px) -> RgbaImage {
    Frame::from(image).part(r).to_image()
}

/// A region where it lies in a frame, before anything of it is copied.
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    pub meta: CutMeta,
    pub pixels: Frame<'a>,
}

impl Seen<'_> {
    pub fn region(&self) -> Region {
        self.meta.region
    }

    /// [`Cut::fingerprint`], of the cut this would be.
    pub fn fingerprint(&self) -> Vec<u8> {
        fingerprint(self.region(), self.pixels)
    }

    pub fn cut(&self) -> Cut {
        self.cut_in(Vec::new())
    }

    /// [`Seen::cut`], in the memory of a cut no longer needed.
    pub fn cut_in(&self, room: Vec<u8>) -> Cut {
        Cut {
            image: self.pixels.to_image_in(room),
            meta: self.meta,
        }
    }
}

/// The largest frame side a cut's meta may claim, pixels: far past any real monitor.
const MAX_FRAME: u32 = 16_384;

impl CutMeta {
    /// Whether this meta can describe a crop of `size` (width, height): a crop with pixels, a
    /// frame of a sane size, the crop inside the frame and a finite HUD offset.
    pub fn check(&self, (w, h): (u32, u32)) -> Result<(), String> {
        let bad = |why: String| Err(format!("bad cut meta: {why}"));
        if w == 0 || h == 0 {
            return bad("an empty crop".into());
        }
        let (fw, fh) = (self.frame_width, self.frame_height);
        if fw == 0 || fh == 0 || fw > MAX_FRAME || fh > MAX_FRAME {
            return bad(format!("a {fw}x{fh} frame"));
        }
        let inside = |at: u32, len: u32, side: u32| at.checked_add(len).is_some_and(|e| e <= side);
        if !inside(self.x, w, fw) || !inside(self.y, h, fh) {
            return bad(format!(
                "a {w}x{h} crop at {},{} past a {fw}x{fh} frame",
                self.x, self.y
            ));
        }
        if !self.hud_dx.is_finite() {
            return bad("a HUD offset that isn't a number".into());
        }
        Ok(())
    }
}

/// Where a file is written before it's renamed into place: `<name>.tmp`, which no reader of the
/// dataset or the cases picks up.
fn temp_name(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    path.with_file_name(name)
}

/// How far apart two fingerprints are: the largest difference of any cell, or `None` when they
/// aren't of the same kind of crop.
pub fn difference(a: &[u8], b: &[u8]) -> Option<u8> {
    if a.len() != b.len() || a.is_empty() {
        return None;
    }
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max()
}

/// Two fingerprints of a region's cuts show the same thing to its lane. Cheap and blind to the
/// game's shimmer, so a lane reads only when something changed:
///
/// - most regions are small, and a changed number moves the mean difference over the grid;
/// - the player list is tall, so one HP digit moves one cell and hardly the mean: there, any
///   cell that moved [`CELL_BELOW`] or more is a change, which is finer than any one row;
/// - a unit put down on the board, or a row of the trait list, moves a few cells and hardly the
///   mean either, but so do units standing idle: there, it takes [`CELLS`] of them.
pub fn similar(region: Region, a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let total: u32 = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as u32).sum();
    if total as f32 / a.len() as f32 >= SIMILAR_BELOW {
        return false;
    }
    let cells = a
        .iter()
        .zip(b)
        .filter(|(x, y)| x.abs_diff(**y) >= CELL_BELOW);
    let moved = cells.count();
    match region {
        Region::Players => moved == 0,
        Region::Board | Region::Traits => moved < CELLS,
        _ => true,
    }
}

/// Mean luma difference under which two fingerprints are the same picture: the capture's own
/// flicker stays well under it, a changed number in a small crop doesn't.
const SIMILAR_BELOW: f32 = 1.5;
/// Luma difference of one cell under which a tall crop's cell is unchanged: past the flicker the
/// collector already calls the same picture (`collector::DUPLICATE_BELOW`).
const CELL_BELOW: u8 = 12;
/// Moved cells that make a change on the board and in the trait list. Over 1,700 seconds of three
/// recordings the mean alone missed 7 of 110 changes and this misses 1, for a tenth more reads of a
/// board that stood still.
const CELLS: usize = 4;

#[cfg(test)]
mod tests {
    use image::Rgba;

    use crate::pixel::luma_fast;

    use super::*;

    fn cut(region: Region, x: u32, y: u32, w: u32, h: u32) -> Cut {
        Cut {
            image: RgbaImage::new(w, h),
            meta: CutMeta {
                region,
                t_ms: 0,
                frame_width: 3440,
                frame_height: 1440,
                hud_dx: 0.0,
                x,
                y,
            },
        }
    }

    #[test]
    fn spots_are_placed_in_the_crop() {
        let screen = Screen::new(3440, 1440);
        let list = Region::Players.px(&screen);
        let c = cut(Region::Players, list.x, list.y, list.w, list.h);
        let row = c.spot(layout::player_row(0));
        // The list has room for long names left of its rows.
        assert_eq!((row.x, row.y), (80, 6));
        assert_eq!(row.x + row.w, list.w);
    }

    #[test]
    fn the_shop_band_runs_the_width_of_the_frame() {
        let screen = Screen::new(3440, 1440);
        let band = Region::Shop.px(&screen);
        assert_eq!((band.x, band.w), (0, 3440));
        assert_eq!(band.y + band.h, 1440);
    }

    /// The dataset's cuts are told apart by it, so the ones already kept must come out the same.
    #[test]
    fn a_fingerprint_is_the_mean_of_each_cells_pixels_whatever_the_size() {
        let sizes = [
            (1, 1),
            (7, 3),
            (23, 25),
            (24, 24),
            (25, 48),
            (100, 47),
            (135, 48),
            (302, 859),
        ];
        for (w, h) in sizes {
            let mut c = cut(Region::Gold, 0, 0, w, h);
            for (x, y, p) in c.image.enumerate_pixels_mut() {
                p.0 = [x * 37 + y * 11, x * y * 5, y * 91 + x, 255].map(|v| v as u8);
            }
            let (gw, gh) = (w.min(24), h.min(24));
            let mut cells = vec![(0u64, 0u64); (gw * gh) as usize];
            for (x, y, p) in c.image.enumerate_pixels() {
                let (sum, n) = &mut cells[(y * gh / h * gw + x * gw / w) as usize];
                *sum += u64::from(luma_fast(p));
                *n += 1;
            }
            let means: Vec<u8> = cells.iter().map(|(sum, n)| (sum / n) as u8).collect();
            assert_eq!(c.fingerprint(), means, "{w}x{h}");
        }
    }

    #[test]
    fn a_crop_is_clipped_to_its_image() {
        let image = RgbaImage::from_fn(9, 7, |x, y| Rgba([x as u8, y as u8, 0, 255]));
        let at = |x, y, w, h| crop(&image, Px { x, y, w, h });
        let inside = at(2, 3, 4, 2);
        assert_eq!(inside.dimensions(), (4, 2));
        assert_eq!(inside.get_pixel(3, 1).0, [5, 4, 0, 255]);
        assert_eq!(at(0, 0, 9, 7), image);
        assert_eq!(at(7, 5, 10, 10).dimensions(), (2, 2));
        assert_eq!(at(20, 20, 5, 5).dimensions(), (0, 0));
    }

    #[test]
    fn fingerprints_tell_a_change_from_noise() {
        let mut a = cut(Region::Gold, 0, 0, 80, 48);
        let print = a.fingerprint();
        assert!(similar(Region::Gold, &print, &a.fingerprint()));
        for p in a.image.pixels_mut() {
            p.0 = [255, 255, 255, 255];
        }
        assert!(!similar(Region::Gold, &print, &a.fingerprint()));
    }

    #[test]
    fn a_changed_digit_in_a_tall_list_is_seen() {
        // The player list's size; one HP digit's worth of pixels turns white.
        let mut a = cut(Region::Players, 0, 0, 302, 858);
        let print = a.fingerprint();
        for y in 400..414 {
            for x in 180..188 {
                a.image.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        let after = a.fingerprint();
        assert!(difference(&print, &after).is_some_and(|d| d > 20));
        // The lane reads it again at once, not at its next periodic re-read.
        assert!(!similar(Region::Players, &print, &after));
        // Faint flicker over the whole list is still the same picture.
        let mut flicker = cut(Region::Players, 0, 0, 302, 858);
        for p in flicker.image.pixels_mut() {
            p.0 = [1, 1, 1, 255];
        }
        assert!(similar(Region::Players, &print, &flicker.fingerprint()));
    }

    #[test]
    fn a_few_cells_moving_is_a_change_on_the_board_and_in_the_trait_list() {
        let still = vec![100; 400];
        let moved = |cells: usize, by: u8| {
            let mut print = still.clone();
            print[..cells].fill(100 + by);
            print
        };
        for region in [Region::Board, Region::Traits] {
            assert!(similar(region, &still, &moved(CELLS - 1, 40)), "idling");
            assert!(!similar(region, &still, &moved(CELLS, CELL_BELOW)));
            assert!(
                similar(region, &still, &moved(40, CELL_BELOW - 1)),
                "flicker"
            );
        }
        assert!(similar(Region::Gold, &still, &moved(CELLS, CELL_BELOW)));
        assert!(!similar(Region::Players, &still, &moved(1, CELL_BELOW)));
    }

    #[test]
    fn a_saved_cut_loads_back_and_leaves_no_temporary_files() {
        let dir = std::env::temp_dir().join(format!("buddy-cut-save-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let c = cut(Region::Gold, 10, 20, 8, 6);
        c.save(&dir.join("5"), serde_json::json!({ "extra": 1 }))
            .expect("save");
        let (back, json) = Cut::load(&dir.join("5.png")).expect("load");
        assert_eq!(back.meta, c.meta);
        assert_eq!(json["extra"], 1);
        let mut names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["5.json", "5.png"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn meta_that_does_not_fit_its_crop_is_rejected() {
        let ok = cut(Region::Gold, 10, 20, 8, 6).meta;
        assert!(ok.check((8, 6)).is_ok());
        assert!(ok.check((0, 6)).is_err());
        assert!(ok.check((3440, 6)).is_err());
        assert!(CutMeta { x: u32::MAX, ..ok }.check((8, 6)).is_err());
        assert!(
            CutMeta {
                frame_width: 0,
                ..ok
            }
            .check((8, 6))
            .is_err()
        );
        assert!(
            CutMeta {
                frame_height: 100_000,
                ..ok
            }
            .check((8, 6))
            .is_err()
        );
        assert!(
            CutMeta {
                hud_dx: f32::NAN,
                ..ok
            }
            .check((8, 6))
            .is_err()
        );
    }
}
