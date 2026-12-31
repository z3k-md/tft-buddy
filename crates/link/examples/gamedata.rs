//! Trims a downloaded game-data export into the bundled `data/gamedata.json`:
//!
//! ```sh
//! curl -sS -o /tmp/set19.json "$(cargo run -q -p buddy-link --example gamedata -- --url 19)"
//! cargo run -q -p buddy-link --example gamedata -- /tmp/set19.json 19 > data/gamedata.json
//! ```

use std::time::{SystemTime, UNIX_EPOCH};

use buddy_link::gamedata::{GameData, METATFT, metatft_path};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let set = |s: &str| s.parse::<u32>().map_err(|e| format!("set {s}: {e}"));
    match args.as_slice() {
        [flag, n] if flag == "--url" => {
            println!("{METATFT}{}", metatft_path(set(n)?));
            Ok(())
        }
        [path, n] => {
            let json = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64);
            let gd = GameData::from_metatft(&json, set(n)?, now)?;
            let out = serde_json::to_string_pretty(&gd).map_err(|e| e.to_string())?;
            println!("{out}");
            Ok(())
        }
        _ => Err("usage: gamedata <export.json> <set> | gamedata --url <set>".into()),
    }
}
