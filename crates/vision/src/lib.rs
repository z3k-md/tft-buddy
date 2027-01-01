//! What reading the screen is built on: a frame's pixels, where the game's UI is in them and the
//! OS's text recognition. And the fast reader of the shop, built on them (docs/compliance.md).

mod band;
mod enlarge;
pub mod frame;
mod hud;
pub mod layout;
mod light;
pub mod ocr;
pub mod shop;
mod wide;

pub use frame::Frame;
pub use layout::Bbox;
pub use light::luma;

#[derive(Debug, thiserror::Error)]
pub enum VisionError {
    #[error("OCR: {0}")]
    Ocr(String),
}
