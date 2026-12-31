//! The set being played: the catalog the readers name champions and traits by.

use std::sync::{Arc, OnceLock};

use buddy_set::{Catalog, CatalogTrait, CollabGroups, ShopNames};

static CATALOG: OnceLock<Arc<Catalog>> = OnceLock::new();

/// Names everything read from here on by `catalog`, the one the app has loaded. Call it before
/// anything is read: what's drawn from the catalog is worked out once. Says whether it was in time.
pub fn use_catalog(catalog: Arc<Catalog>) -> bool {
    CATALOG.set(catalog).is_ok()
}

/// The catalog given to [`use_catalog`]; the bundled one when none was by now.
pub(crate) fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(|| Arc::new(Catalog::bundled()))
}

/// The set's Collab groups, if it has them.
pub(crate) fn collab() -> Option<&'static CollabGroups> {
    static GROUPS: OnceLock<Option<CollabGroups>> = OnceLock::new();
    let groups = GROUPS.get_or_init(|| CollabGroups::for_catalog(catalog()));
    groups.as_ref()
}

/// The champions a card's or a panel's name can mean: none for one the catalog hasn't got.
pub(crate) fn shop_names() -> &'static ShopNames {
    static NAMES: OnceLock<ShopNames> = OnceLock::new();
    NAMES.get_or_init(|| ShopNames::new(catalog()))
}

/// How many champions a trait's first tier takes.
pub(crate) fn first_tier(t: &CatalogTrait) -> u8 {
    t.breakpoints.first().map_or(1, |&n| n as u8)
}
