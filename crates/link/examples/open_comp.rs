//! Opens a comp up from the ranked boards the app has on disk, with the time it took:
//!
//!   cargo run --release -p buddy-link --example open_comp -- <app data folder> <comp name> [ask]
//!
//! `ask` is JSON with any of [`CompAsk`]'s picks. The board it starts from is the comp's most
//! played at level 8 or above, as in the Meta list. The answer goes to stdout as JSON.

use std::path::PathBuf;
use std::time::Instant;

use buddy_link::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: open_comp <app data folder> <comp name> [ask]";
    let folder = PathBuf::from(args.next().ok_or(usage)?);
    let name = args.next().ok_or(usage)?;
    let picks: serde_json::Value = serde_json::from_str(&args.next().unwrap_or("{}".into()))?;
    let stats = StatsCache::new(folder.join(StatsCache::FILE))
        .load()
        .ok_or("no stats pack")?
        .pack;
    let boards = BoardStore::new(folder.join(BoardStore::DIR))
        .load(&stats.explorer.ok_or("no board files")?)
        .ok_or("the boards aren't all there")?;
    let items = SetPackCache::new(folder.join("setpack.json"))
        .load()
        .ok_or("no catalog")?
        .pack
        .items;
    let emblems: Vec<String> = items
        .iter()
        .filter(|i| i.category == ItemCategory::Emblem)
        .map(|i| i.id.clone())
        .collect();
    let recipes: Vec<Recipe> = items
        .into_iter()
        .filter_map(|i| {
            let (a, b) = i.components?;
            Some(Recipe {
                item: i.id,
                components: [a, b],
                completed: i.category == ItemCategory::Completed,
            })
        })
        .collect();
    let comp = stats
        .comps
        .iter()
        .find(|c| c.name == name)
        .ok_or("no such comp")?;
    let lineup = comp
        .lineups
        .iter()
        .filter(|l| l.level >= 8)
        .max_by_key(|l| l.count)
        .ok_or("no late board")?;
    let mut ask = serde_json::json!({
        "key": comp.key, "lineup": lineup.unit_ids, "with_emblem": null, "emblem": null,
        "swap": null, "adds": [],
    });
    for (pick, value) in picks.as_object().ok_or(usage)? {
        ask[pick] = value.clone();
    }
    let started = Instant::now();
    let view = boards.open_comp(&serde_json::from_value(ask)?, &recipes, &emblems);
    eprintln!("opened in {:?}", started.elapsed());
    println!("{}", serde_json::to_string_pretty(&view)?);
    let started = Instant::now();
    let split = boards.emblem_split(&emblems);
    eprintln!("{} comps split in {:?}", split.len(), started.elapsed());
    Ok(())
}
