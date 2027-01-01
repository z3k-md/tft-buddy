//! The readers name champions by the catalog the app loaded, not the bundled one. A test file of
//! its own, because a process keeps the first catalog it's given.

use std::sync::Arc;

use buddy_gamestate::lineup::{Member, solve};
use buddy_gamestate::set::use_catalog;
use buddy_gamestate::state::{TraitRow, TraitsRead};
use buddy_set::Catalog;

#[test]
fn a_champion_only_the_loaded_catalog_has_is_named() {
    let mut catalog = Catalog::bundled();
    // Amumu has one trait, which no one else has. Here the trait and its champion are new.
    let amumu = catalog
        .units
        .iter_mut()
        .find(|u| u.id == "DA_Amumu19")
        .unwrap();
    amumu.id = "DA_Newcomer19".into();
    let own = amumu.traits[0].clone();
    let new = catalog.traits.iter_mut().find(|t| t.id == own).unwrap();
    new.name = "New Trait".into();
    assert!(use_catalog(Arc::new(catalog)));

    let list = TraitsRead {
        rows: vec![TraitRow {
            name: Some("New Trait".into()),
            count: 1,
            active: true,
        }],
        more: Some(0),
    };
    let line = solve(&list, &[Member::default()]).unwrap();
    let guess = line.answers[0].guess.as_ref().unwrap();
    assert_eq!(guess.unit_id, "DA_Newcomer19");
    assert!(
        !use_catalog(Arc::new(Catalog::bundled())),
        "too late for another"
    );
}
