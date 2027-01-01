//! The catalog of the bundled set pack, and of the frozen Set 19 one.

use std::collections::HashSet;

use buddy_set::testing::{set19, set19_pack};
use buddy_set::*;
use serde_json::Value;

/// The bundled pack is refreshed from the live patch, so this has no counts or names. It must read
/// without losing a field and build a catalog as sound as [`Catalog`] says, with what the board and
/// team codes need on every unit.
#[test]
fn the_bundled_set_pack_builds_a_sound_catalog() {
    let raw: Value = serde_json::from_str(include_str!("../../../data/setpack.json")).unwrap();
    let pack = SetPack::bundled();
    assert_eq!(serde_json::to_value(&pack).unwrap(), raw);
    // The app puts it to use as it is, so it speaks the contract version a cached pack must.
    assert_eq!(pack.schema, SetPack::SCHEMA);

    let c = Catalog::from_setpack(&pack);
    let units: HashSet<&str> = c.units.iter().map(|u| u.id.as_str()).collect();
    let traits: HashSet<&str> = c.traits.iter().map(|t| t.id.as_str()).collect();
    let items: HashSet<&str> = c.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(units.len(), c.units.len());
    assert_eq!(traits.len(), c.traits.len());
    assert_eq!(items.len(), c.items.len());

    let names: HashSet<&str> = c.units.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(names.len(), c.units.len());
    let planner_ids: HashSet<u16> = c.units.iter().filter_map(|u| u.planner_id).collect();
    assert_eq!(planner_ids.len(), c.units.len());
    assert!(planner_ids.iter().all(|id| (1..=0xfff).contains(id)));
    for u in &c.units {
        assert!((1..=7).contains(&u.cost), "{}", u.id);
        assert!(u.traits.iter().all(|t| traits.contains(&**t)), "{}", u.id);
        assert_ne!(u.role, Role::Unknown, "{}", u.id);
        assert!(u.range.is_some_and(|r| r >= 1), "{}", u.id);
    }
    for t in &c.traits {
        assert!(t.breakpoints.first().is_some_and(|&n| n > 0), "{}", t.id);
        assert!(t.breakpoints.is_sorted_by(|a, b| a < b), "{}", t.id);
    }
    for i in &c.items {
        let granted = i.grants_trait.as_deref();
        assert_eq!(granted.is_some(), i.kind == ItemKind::Emblem, "{}", i.id);
        assert!(granted.is_none_or(|t| traits.contains(t)), "{}", i.id);
        let mut parts = i.components.iter().flatten();
        assert!(parts.all(|part| items.contains(&**part)), "{}", i.id);
    }
}

#[test]
fn the_set19_catalog_is_in_order_and_maps_its_special_cases() {
    let c = set19();
    assert!(c.units.is_sorted_by_key(|u| (u.cost, &u.name)));
    assert!(c.traits.is_sorted_by_key(|t| &t.name));
    assert!(c.items.is_sorted_by_key(|i| (i.kind, &i.name)));
    assert_eq!(c.unit("DA_BaronNashor19").unwrap().slots, 2);
    let collab = c.trait_("DA_Collab19").unwrap();
    assert!(collab.lobby_dependent && collab.kind != Some(TraitKind::Unique));
    let emblem = c.item("DA_KDA19_Emblem").unwrap();
    assert_eq!(emblem.kind, ItemKind::Emblem);
    assert_eq!(emblem.grants_trait.as_deref(), Some("DA_KDA19"));
    let ie = c.item("DA_InfinityEdge").unwrap();
    assert_eq!(
        ie.components,
        Some([
            "DA_Component_BFSword".to_owned(),
            "DA_Component_SparringGloves".to_owned()
        ])
    );
}

#[test]
fn front_liners_by_role_and_range() {
    let c = set19();
    let front = |id: &str| c.unit(id).unwrap().front_liner();
    assert!(front("DA_Braum19")); // tank
    assert!(front("DA_BaronNashor19")); // fighter, range 2
    assert!(front("DA_Briar19")); // assassin, melee
    assert!(front("DA_Smeech19")); // specialist, range 1
    assert!(!front("DA_Nidalee19")); // fighter, range 6
    assert!(!front("DA_Jinx19")); // carry
    assert!(!front("DA_Lux19")); // caster
    assert!(!front("DA_Sona19")); // specialist, range 10
    let mut unknown = c.unit("DA_Jinx19").unwrap().clone();
    unknown.role = Role::Unknown;
    unknown.range = None;
    assert!(!unknown.front_liner());
    unknown.range = Some(1);
    assert!(unknown.front_liner());
}

/// Every Set 19 trait is an origin, a class or a unit's own, and every unit has an origin or a
/// unique trait (the game's five-costs stand for their own origin), so the browser's Origin view
/// holds every champion.
#[test]
fn every_set19_trait_has_a_kind_and_every_unit_an_origin() {
    let c = set19();
    for t in &c.traits {
        assert!(t.kind.is_some(), "{} has no kind", t.id);
    }
    let kind = |id: &str| c.trait_(id).unwrap().kind;
    for u in &c.units {
        assert!(
            u.traits
                .iter()
                .any(|t| matches!(kind(t), Some(TraitKind::Origin | TraitKind::Unique))),
            "{} has no origin",
            u.id
        );
    }
    assert_eq!(kind("DA_KDA19"), Some(TraitKind::Origin));
    assert_eq!(kind("DA_Mosher19"), Some(TraitKind::Class));
    assert_eq!(kind("DA_Sona19_UniqueTrait"), Some(TraitKind::Unique));
}

/// Nothing says so in a pack, so it goes for a set this app has no list of traits for too.
#[test]
fn a_trait_two_units_list_is_neithers_own() {
    let mut pack = set19_pack();
    let sonas = "DA_Sona19_UniqueTrait";
    let jinx = pack.units.iter_mut().find(|u| u.id == "DA_Jinx19");
    jinx.unwrap().traits.push(sonas.to_owned());
    let kind = Catalog::from_setpack(&pack).trait_(sonas).unwrap().kind;
    assert_eq!(kind, None);
}
