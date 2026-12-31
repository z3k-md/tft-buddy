//! Reads the app's data folder for the examples that query the ranked boards.

use std::path::Path;
use std::sync::Arc;

use buddy_link::*;
use buddy_set::{Catalog, SetPack};

/// The folder's stats pack, boards and catalog.
pub fn load(
    folder: &Path,
) -> Result<(StatsPack, Boards, Arc<Catalog>), Box<dyn std::error::Error>> {
    let stats = Cache::<StatsPack>::new(folder)
        .load()
        .ok_or("no stats pack")?
        .pack;
    let pack = Cache::<SetPack>::new(folder).load().ok_or("no catalog")?;
    let catalog = Arc::new(Catalog::from_setpack(&pack.pack));
    let boards = BoardStore::new(folder.join(BoardStore::DIR), catalog.clone())
        .load(
            stats.explorer.as_ref().ok_or("no board files")?,
            &Sample::default(),
        )
        .ok_or("the boards aren't all there")?;
    Ok((stats, boards, catalog))
}
