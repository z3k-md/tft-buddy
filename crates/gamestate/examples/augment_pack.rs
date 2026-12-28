//! Draws the pack of augment icons the reader knows augments by (`src/augments.rs`):
//! `cargo run -p buddy-gamestate --example augment_pack -- <dir>`, which
//! `bun scripts/augments.ts` runs. The folder has `augments.json`, a list of `{info, art,
//! recoloured}` with `art` a PNG in the folder, and the pack is written over the bundled one.
use std::path::{Path, PathBuf};

use buddy_gamestate::augments::{Entry, Info, Pack};
use serde::Deserialize;

#[derive(Deserialize)]
struct Listed {
    info: Info,
    art: String,
    recoloured: bool,
}

fn main() -> Result<(), String> {
    let dir = PathBuf::from(std::env::args().nth(1).ok_or("which folder?")?);
    let list = std::fs::read(dir.join("augments.json")).map_err(|e| e.to_string())?;
    let list: Vec<Listed> = serde_json::from_slice(&list).map_err(|e| e.to_string())?;
    let entry = |l: Listed| {
        let art = image::open(dir.join(&l.art)).map_err(|e| format!("{}: {e}", l.art))?;
        Ok(Entry {
            info: l.info,
            art: art.to_rgba8(),
            recoloured: l.recoloured,
        })
    };
    let entries = list.into_iter().map(entry).collect::<Result<_, String>>()?;
    let (list, pictures) = Pack::build(entries)?;
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let write = |name: &str, bytes: &[u8]| {
        std::fs::write(src.join(name), bytes).map_err(|e| format!("{name}: {e}"))
    };
    write("augments.json", list.as_bytes())?;
    write("augments.bin", &pictures)?;
    println!("{} icons", list.lines().count() - 2);
    Ok(())
}
