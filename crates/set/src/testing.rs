//! For tests, this crate's and others': Set 19 as it was frozen, so a refresh of
//! `data/setpack.json` changes none of them.

use crate::{Catalog, SetPack};

/// `tests/fixtures/setpack.set19.json`, a copy of the bundled pack.
pub fn set19_pack() -> SetPack {
    serde_json::from_str(include_str!("../tests/fixtures/setpack.set19.json")).unwrap()
}

/// The catalog of [`set19_pack`].
pub fn set19() -> Catalog {
    Catalog::from_setpack(&set19_pack())
}
