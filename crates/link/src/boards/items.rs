//! What each item is, which the boards don't say.

use super::Boards;
use super::numbers::ItemNo;

/// A finished build.
pub(super) const SLOTS: usize = 3;
/// Each takes all of its holder's slots, and fills the other two with items nobody built.
pub(crate) const THIEFS_GLOVES: [&str; 2] = ["DA_ThiefsGloves", "DA_ThiefsGlovesRadiant"];

/// The catalog's say on items: fixed while the app runs.
#[derive(Debug, Clone, Default)]
pub struct ItemRules {
    pub recipes: Vec<Recipe>,
    /// The emblems' ids.
    pub emblems: Vec<String>,
}

/// A craftable item and the two components it is made from.
#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub item: String,
    pub components: [String; 2],
    /// A completed item, not an emblem or the like: what a carry's build is finished with.
    pub completed: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ItemKind {
    pub emblem: bool,
    /// [`Recipe::completed`].
    pub completed: bool,
    pub thiefs_gloves: bool,
}

impl ItemRules {
    pub(super) fn kind(&self, id: &str) -> ItemKind {
        ItemKind {
            emblem: self.emblems.iter().any(|e| e == id),
            completed: self.recipes.iter().any(|r| r.completed && r.item == id),
            thiefs_gloves: THIEFS_GLOVES.contains(&id),
        }
    }
}

/// Each of the items once.
pub(super) fn distinct(items: &[ItemNo]) -> impl Iterator<Item = ItemNo> {
    let each = items.iter().enumerate();
    each.filter(|&(at, item)| !items[..at].contains(item))
        .map(|(_, &item)| item)
}

impl Boards {
    /// Whether the items `on` a champion leave it no slot.
    pub(super) fn finished(&self, on: &[ItemNo]) -> bool {
        on.len() == SLOTS || on.iter().any(|&i| self.kind(i).thiefs_gloves)
    }
}
