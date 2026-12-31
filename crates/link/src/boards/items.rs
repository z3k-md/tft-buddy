//! What the catalog knows and the boards don't say: what each item is, and each champion's traits.

use super::Boards;
use super::numbers::ItemNo;

/// A finished build.
pub(super) const SLOTS: usize = 3;
/// Each takes all of its holder's slots, and fills the other two with items nobody built.
pub(crate) const THIEFS_GLOVES: [&str; 2] = ["DA_ThiefsGloves", "DA_ThiefsGlovesRadiant"];

/// The catalog's say on what is on the boards: fixed while the app runs.
#[derive(Debug, Clone, Default)]
pub struct CatalogRules {
    pub recipes: Vec<Recipe>,
    pub emblems: Vec<Emblem>,
    /// Item ids.
    pub artifacts: Vec<String>,
    pub radiants: Vec<String>,
    pub champions: Vec<Champion>,
    pub traits: Vec<Trait>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Emblem {
    pub item: String,
    /// The trait it gives.
    pub trait_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Champion {
    pub id: String,
    pub cost: u8,
    pub tank: bool,
    pub trait_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trait {
    pub id: String,
    pub name: String,
    /// Ascending.
    pub breakpoints: Vec<u32>,
    /// One champion's own.
    pub unique: bool,
    /// Counts its champions' stars, not the champions.
    pub counts_stars: bool,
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
    pub artifact: bool,
    pub radiant: bool,
    pub thiefs_gloves: bool,
}

impl ItemKind {
    /// Few games offer one.
    pub fn special(self) -> bool {
        self.artifact || self.radiant
    }
}

impl CatalogRules {
    pub(super) fn kind(&self, id: &str) -> ItemKind {
        ItemKind {
            emblem: self.emblems.iter().any(|e| e.item == id),
            completed: self.recipes.iter().any(|r| r.completed && r.item == id),
            artifact: self.artifacts.iter().any(|a| a == id),
            radiant: self.radiants.iter().any(|r| r == id),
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
