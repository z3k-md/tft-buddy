//! The catalog the UI's tests read.

use super::*;

#[test]
fn the_fixture_catalog_is_a_slice_of_set19s() {
    let full = serde_json::to_value(set19()).unwrap();
    let fixture: Value = fixture("catalog.json");
    for (key, slice) in fixture.as_object().unwrap() {
        match (slice.as_array(), full[key].as_array()) {
            (Some(slice), Some(all)) => slice.iter().for_each(|of| {
                assert!(all.contains(of), "{key}: {of}");
            }),
            _ => assert_eq!(slice, &full[key], "{key}"),
        }
    }
}
