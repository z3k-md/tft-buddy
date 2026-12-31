//! Reads the shop out of captured frames: the five cards' names and trait lines, from pixels and
//! the OS's text recognition alone (docs/compliance.md).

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

#[derive(Debug, thiserror::Error)]
pub enum VisionError {
    #[error("OCR: {0}")]
    Ocr(String),
}
