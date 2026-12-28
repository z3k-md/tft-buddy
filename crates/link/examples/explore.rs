//! Answers Explorer's question from the ranked boards the app has on disk, with the time it took:
//!
//!   cargo run --release -p buddy-link --example explore -- <app data folder> <id>...
//!
//! The folder holds `stats.json`, `boards/` and the catalog, `setpack.json`. An id is a finished
//! item's, a component's or a champion's. The answer goes to stdout as JSON. With no ids, each line
//! of stdin is a selection, answered on a line of its own.

mod common;

use std::io::BufRead;
use std::path::PathBuf;
use std::time::Instant;

use buddy_link::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(
        args.next()
            .ok_or("usage: explore <app data folder> <id>...")?,
    );
    let ids: Vec<String> = args.collect();
    let (_, boards, items) = common::load(&folder)?;
    let recipes = common::recipes(&items);
    let answer = |ids: &[String]| -> Result<(), Box<dyn std::error::Error>> {
        let mut held = Holding::default();
        for id in ids {
            let item = items.iter().find(|i| i.id == *id);
            match item.map(|i| i.category) {
                None => held.units.push(id.clone()),
                Some(ItemCategory::Component) => held.components.push(id.clone()),
                Some(_) => held.items.push(id.clone()),
            }
        }
        let started = Instant::now();
        let answer = boards.explore(&held, &recipes)?;
        eprintln!("{} boards in {:?}", answer.boards, started.elapsed());
        println!("{}", serde_json::to_string(&answer)?);
        Ok(())
    };
    if !ids.is_empty() {
        return answer(&ids);
    }
    for line in std::io::stdin().lock().lines() {
        answer(
            &line?
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>(),
        )?;
    }
    Ok(())
}
