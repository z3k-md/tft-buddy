//! The catalog the UI's tests read.

use super::*;

#[test]
fn the_fixture_catalog_is_a_slice_of_set19s() {
    let full = set19();
    let fixture: Catalog = fixture("catalog.json");
    assert_eq!((fixture.set, &fixture.version), (full.set, &full.version));
    for u in &fixture.units {
        assert_eq!(Some(u), full.unit(&u.id), "{}", u.id);
    }
    for t in &fixture.traits {
        assert_eq!(Some(t), full.trait_(&t.id), "{}", t.id);
    }
    for i in &fixture.items {
        assert_eq!(Some(i), full.item(&i.id), "{}", i.id);
    }
}
