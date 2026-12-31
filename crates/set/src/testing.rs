use crate::Catalog;

/// The frozen Set 19 catalog: a refresh of `data/setpack.json` changes no test.
pub fn set19() -> Catalog {
    let pack = include_str!("../../planner/tests/fixtures/setpack.set19.json");
    Catalog::from_setpack(&serde_json::from_str(pack).unwrap())
}
