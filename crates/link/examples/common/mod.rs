//! Reads the app's data folder for the examples that query the ranked boards.

use std::path::Path;

use buddy_link::*;

/// The folder's stats pack, boards and items.
pub fn load(
    folder: &Path,
) -> Result<(StatsPack, Boards, Vec<SetPackItem>), Box<dyn std::error::Error>> {
    let stats = Cache::<StatsPack>::new(folder)
        .load()
        .ok_or("no stats pack")?
        .pack;
    let items = Cache::<SetPack>::new(folder)
        .load()
        .ok_or("no catalog")?
        .pack
        .items;
    let boards = BoardStore::new(folder.join(BoardStore::DIR), rules(&items))
        .load(stats.explorer.as_ref().ok_or("no board files")?)
        .ok_or("the boards aren't all there")?;
    Ok((stats, boards, items))
}

fn rules(items: &[SetPackItem]) -> ItemRules {
    let recipe = |i: &SetPackItem| {
        let (a, b) = i.components.clone()?;
        Some(Recipe {
            item: i.id.clone(),
            components: [a, b],
            completed: i.category == ItemCategory::Completed,
        })
    };
    let emblems = items.iter().filter(|i| i.category == ItemCategory::Emblem);
    ItemRules {
        recipes: items.iter().filter_map(recipe).collect(),
        emblems: emblems.map(|i| i.id.clone()).collect(),
    }
}
