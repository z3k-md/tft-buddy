//! Breaks a board down by the ranked boards the app has on disk, with the time it took:
//!
//!   cargo run --release -p buddy-link --example breakdown -- <app data folder> <comp name | unit ids>
//!
//! The board is the comp's most played at level 8 or above, as in the Comps list, or the champions
//! with these ids, separated by commas. The answer goes to stdout as JSON.

mod common;

use std::path::PathBuf;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: breakdown <app data folder> <comp name | unit ids>";
    let folder = PathBuf::from(args.next().ok_or(usage)?);
    let what = args.next().ok_or(usage)?;
    let (stats, boards, _) = common::load(&folder)?;
    let comp = stats.comps.iter().find(|c| c.name == what);
    let late = comp.and_then(|c| {
        let late = c.lineups.iter().filter(|l| l.level >= 8);
        late.max_by_key(|l| l.count)
    });
    let team = late.map_or_else(
        || what.split(',').map(String::from).collect(),
        |l| l.unit_ids.clone(),
    );
    let started = Instant::now();
    let found = boards.breakdown(&team, &[]);
    eprintln!("broken down in {:?}", started.elapsed());
    println!("{}", serde_json::to_string_pretty(&found)?);
    Ok(())
}
