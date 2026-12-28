//! Draws the pack of portraits the reader knows champions by (`src/faces.rs`):
//! `cargo run -p buddy-gamestate --example face_pack -- <dir>`, which `bun scripts/faces.ts` runs.
//! The folder has each champion's art, `<unit id>.png`, and the pack is written over the bundled
//! one.
use std::path::{Path, PathBuf};

use buddy_gamestate::faces::Faces;

fn main() -> Result<(), String> {
    let dir = PathBuf::from(std::env::args().nth(1).ok_or("which folder?")?);
    let art = |id: &str| {
        let art = image::open(dir.join(format!("{id}.png"))).map_err(|e| format!("{id}: {e}"))?;
        Ok(art.to_rgba8())
    };
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/faces.bin");
    std::fs::write(pack, Faces::build(art)?).map_err(|e| e.to_string())
}
