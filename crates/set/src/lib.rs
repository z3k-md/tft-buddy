//! The set being played, which everything else stands on: its champions, traits and items
//! ([`Catalog`]), built from the [`SetPack`] the catalog server sends or the one bundled, and what
//! the text on a card or a panel says of them ([`ShopNames`], [`CollabGroups::says`]).
//!
//! What the pack leaves out of Set 19 is in `set19.rs`: that and `data/` are what a new set changes.
//!
//! Portable, and asks no one for anything.

mod catalog;
mod collab;
mod names;
mod pack;
mod set19;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use catalog::{
    Catalog, CatalogItem, CatalogSummon, CatalogTrait, CatalogUnit, ItemKind, Role, TraitKind,
};
pub use collab::CollabGroups;
pub use names::{ShopNames, name_key};
pub use pack::{SetPack, SetPackItem, SetPackTrait, SetPackUnit};
pub use set19::{DUMMIES, STAR_COUNTED, TOWER, is_dummy};
