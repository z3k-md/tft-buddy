//! Reads the app's data folder for the examples that query the ranked boards.

use std::path::Path;

use buddy_link::*;

/// The folder's stats pack, boards and items.
pub fn load(
    folder: &Path,
) -> Result<(StatsPack, Boards, Vec<SetPackItem>), Box<dyn std::error::Error>> {
    let stats = StatsCache::new(folder.join(StatsCache::FILE))
        .load()
        .ok_or("no stats pack")?
        .pack;
    let boards = BoardStore::new(folder.join(BoardStore::DIR))
        .load(stats.explorer.as_ref().ok_or("no board files")?)
        .ok_or("the boards aren't all there")?;
    let pack = SetPackCache::new(folder.join(SetPackCache::FILE))
        .load()
        .ok_or("no catalog")?
        .pack;
    Ok((stats, boards, pack.items))
}

pub fn recipes(items: &[SetPackItem]) -> Vec<Recipe> {
    items
        .iter()
        .filter_map(|i| {
            let (a, b) = i.components.clone()?;
            Some(Recipe {
                item: i.id.clone(),
                components: [a, b],
                completed: i.category == ItemCategory::Completed,
            })
        })
        .collect()
}
