//! A cut: one region's crop of one frame, as the ingress hands it to that region's pipeline.

mod fingerprint;
mod region;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use buddy_vision::Frame;
use image::{ImageFormat, RgbaImage, imageops};
use serde::{Deserialize, Serialize};

pub use self::fingerprint::{difference, similar};
pub use self::region::Region;
use crate::layout::{Px, Screen, Spot};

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
        let spot = spot.px(&self.screen());
        let (width, height) = self.image.dimensions();
        let across = |x: u32| x.saturating_sub(self.meta.x).min(width);
        let down = |y: u32| y.saturating_sub(self.meta.y).min(height);
        let (x, y) = (across(spot.x), down(spot.y));
        Px {
            x,
            y,
            w: across(spot.x + spot.w) - x,
            h: down(spot.y + spot.h) - y,
        }
    }

    /// A point of the board in this crop's pixels, inside it or not. Its x is from the window's centre
    /// and its y from the top, in reference units.
    pub fn at(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let screen = self.screen();
        (
            screen.centre_x() + x * screen.scale - self.meta.x as f32,
            y * screen.scale - self.meta.y as f32,
        )
    }

    /// The point of the board that one of this crop's pixels shows: [`Cut::at`] undone.
    pub fn units_at(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let screen = self.screen();
        (
            (self.meta.x as f32 + x - screen.centre_x()) / screen.scale,
            (self.meta.y as f32 + y) / screen.scale,
        )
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
        fingerprint::fingerprint(self.region(), (&self.image).into())
    }

    /// Saves the crop as `<path>.png` and its meta beside it as `<path>.json`, with `extra`
    /// fields (a case's expected reading, a collected cut's reading) merged into the JSON.
    ///
    /// Both are written under temporary names first and renamed into place, the PNG then the
    /// JSON, so a reader never finds half a file, and a JSON (what every reader starts from)
    /// always has its PNG. A failure leaves what was there before.
    pub fn save(&self, path: &Path, extra: serde_json::Value) -> Result<(), String> {
        let mut json = serde_json::json!({ "meta": self.meta });
        if let (Some(obj), serde_json::Value::Object(more)) = (json.as_object_mut(), extra) {
            obj.extend(more);
        }
        let (png, json_file) = (path.with_extension("png"), path.with_extension("json"));
        let (png_tmp, json_tmp) = (temp_name(&png), temp_name(&json_file));
        let write = || -> Result<(), Box<dyn Error>> {
            self.image.save_with_format(&png_tmp, ImageFormat::Png)?;
            fs::write(&json_tmp, serde_json::to_string_pretty(&json)?)?;
            let before = fs::read(&png).ok();
            fs::rename(&png_tmp, &png)?;
            fs::rename(&json_tmp, &json_file).inspect_err(|_| {
                let _ = match &before {
                    Some(before) => fs::write(&png, before),
                    None => fs::remove_file(&png),
                };
            })?;
            Ok(())
        };
        write().map_err(|e| {
            let _ = fs::remove_file(&png_tmp);
            let _ = fs::remove_file(&json_tmp);
            e.to_string()
        })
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

/// Where a file is written before it's renamed into place: `<name>.tmp`, which no reader of the
/// dataset or the cases picks up.
fn temp_name(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    path.with_file_name(name)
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
        fingerprint::fingerprint(self.region(), self.pixels)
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

#[cfg(test)]
mod tests {
    use image::Rgba;
    use serde_json::json;

    use super::*;
    use crate::layout;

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
    fn a_saved_cut_loads_back_and_leaves_no_temporary_files() {
        let dir = std::env::temp_dir().join(format!("buddy-cut-save-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let c = cut(Region::Gold, 10, 20, 8, 6);
        c.save(&dir.join("5"), json!({ "extra": 1 })).expect("save");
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
    fn a_cut_that_cant_be_saved_leaves_what_was_there() {
        let dir = std::env::temp_dir().join(format!("buddy-cut-unsaved-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // Folders in the way of its JSON.
        fs::create_dir_all(dir.join("5.json")).unwrap();
        fs::create_dir_all(dir.join("6.json")).unwrap();
        fs::write(dir.join("5.png"), "the old picture").unwrap();
        for name in ["5", "6"] {
            let saved = cut(Region::Gold, 10, 20, 8, 6).save(&dir.join(name), json!({}));
            assert!(saved.is_err());
        }
        assert_eq!(fs::read(dir.join("5.png")).unwrap(), b"the old picture");
        let mut names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["5.json", "5.png", "6.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn meta_that_does_not_fit_its_crop_is_rejected() {
        let meta = cut(Region::Gold, 10, 20, 8, 6).meta;
        let fits = |size, change: fn(&mut CutMeta)| {
            let mut meta = meta;
            change(&mut meta);
            meta.check(size).is_ok()
        };
        assert!(fits((8, 6), |_| {}));
        assert!(!fits((0, 6), |_| {}), "no pixels");
        assert!(!fits((3440, 6), |_| {}), "past the frame");
        assert!(!fits((8, 6), |m| m.x = u32::MAX));
        assert!(!fits((8, 6), |m| m.frame_width = 0));
        assert!(!fits((8, 6), |m| m.frame_height = 100_000));
        assert!(!fits((8, 6), |m| m.hud_dx = f32::NAN));
    }
}
