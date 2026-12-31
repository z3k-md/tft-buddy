//! What the catalog says of the items on the boards.

use buddy_set::{Catalog, CatalogItem, ItemKind};

use super::Boards;
use super::numbers::ItemNo;

/// A finished build.
pub(super) const SLOTS: usize = 3;
/// Each takes all of its holder's slots, and fills the other two with items nobody built.
pub(crate) const THIEFS_GLOVES: [&str; 2] = ["DA_ThiefsGloves", "DA_ThiefsGlovesRadiant"];

/// Looked up once: the queries ask it of every item on every board.
#[derive(Debug, Clone, Copy)]
pub(super) struct ItemFacts {
    pub emblem: bool,
    /// See [`is_completed`].
    pub completed: bool,
    pub artifact: bool,
    pub radiant: bool,
    pub thiefs_gloves: bool,
}

impl ItemFacts {
    pub fn of(catalog: &Catalog, id: &str) -> Self {
        let item = catalog.item(id);
        let is = |kind| item.is_some_and(|i| i.kind == kind);
        Self {
            emblem: is(ItemKind::Emblem),
            completed: item.is_some_and(is_completed),
            artifact: is(ItemKind::Artifact),
            radiant: is(ItemKind::Radiant),
            thiefs_gloves: THIEFS_GLOVES.contains(&id),
        }
    }

    /// Few games offer one.
    pub fn special(self) -> bool {
        self.artifact || self.radiant
    }
}

/// What a carry's build is finished with. The set pack also lists some the game no longer makes,
/// without components.
pub(super) fn is_completed(item: &CatalogItem) -> bool {
    item.kind == ItemKind::Completed && item.components.is_some()
}

/// Each of the items once.
pub(super) fn distinct(items: &[ItemNo]) -> impl Iterator<Item = ItemNo> {
    let each = items.iter().enumerate();
    each.filter(|&(at, item)| !items[..at].contains(item))
        .map(|(_, &item)| item)
}

impl Boards {
    /// Every item made of components, with the two.
    pub(super) fn recipes(&self) -> impl Iterator<Item = (&CatalogItem, &[String; 2])> {
        let items = self.catalog.items.iter();
        items.filter_map(|i| Some((i, i.components.as_ref()?)))
    }

    /// Whether the items `on` a champion leave it no slot.
    pub(super) fn finished(&self, on: &[ItemNo]) -> bool {
        on.len() == SLOTS || on.iter().any(|&i| self.about(i).thiefs_gloves)
    }
}
