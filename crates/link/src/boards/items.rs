//! What each item is, which the boards don't say.

use super::Boards;
use super::numbers::ItemNo;

/// A finished build.
pub(super) const SLOTS: usize = 3;
/// It fills its holder's other slots with items nobody built.
pub(super) const THIEFS_GLOVES: &str = "DA_ThiefsGloves";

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
            thiefs_gloves: id == THIEFS_GLOVES,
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
    /// The items somebody built, of those `on` a champion.
    pub(super) fn built<'a>(&self, on: &'a [ItemNo]) -> &'a [ItemNo] {
        match on.iter().position(|&i| self.kind(i).thiefs_gloves) {
            Some(at) => &on[at..=at],
            None => on,
        }
    }

    /// The build `on` a champion when it's finished: three items, or Thief's Gloves alone.
    pub(super) fn finished<'a>(&self, on: &'a [ItemNo]) -> Option<&'a [ItemNo]> {
        let built = self.built(on);
        let whole = built.len() == SLOTS || built.iter().any(|&i| self.kind(i).thiefs_gloves);
        whole.then_some(built)
    }
}
