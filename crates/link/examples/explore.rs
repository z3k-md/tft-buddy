//! Answers Explorer's question from the ranked boards the app has on disk, with the time it took:
//!
//!   cargo run --release -p buddy-link --example explore -- <app data folder> <id>...
//!
//! The folder holds `stats.json`, `boards/` and the catalog, `setpack.json`. An id is a finished
//! item's, a component's or a champion's. The answer goes to stdout as JSON. With no ids, each line
//! of stdin is a selection, answered on a line of its own.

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
    let cached = StatsCache::new(folder.join(StatsCache::FILE))
        .load()
        .ok_or("no stats pack")?;
    let files = cached.pack.explorer.ok_or("no board files")?;
    let boards = BoardStore::new(folder.join(BoardStore::DIR))
        .load(&files)
        .ok_or("the boards aren't all there")?;
    let pack = SetPackCache::new(folder.join("setpack.json"))
        .load()
        .ok_or("no catalog")?
        .pack;
    let recipes: Vec<Recipe> = pack
        .items
        .iter()
        .filter_map(|i| {
            let (a, b) = i.components.clone()?;
            Some(Recipe {
                item: i.id.clone(),
                components: [a, b],
                completed: i.category == ItemCategory::Completed,
            })
        })
        .collect();
    let answer = |ids: &[String]| -> Result<(), Box<dyn std::error::Error>> {
        let mut held = Holding::default();
        for id in ids {
            let item = pack.items.iter().find(|i| i.id == *id);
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
