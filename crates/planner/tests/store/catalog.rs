//! The catalog, over the frozen Set 19 pack (fixtures.rs checks the bundled one).

use super::*;

#[test]
fn the_set19_catalog_orders_its_items_and_maps_its_special_cases() {
    let c = set19();
    assert!(
        c.items
            .windows(2)
            .all(|w| (w[0].kind as u8, &w[0].name) <= (w[1].kind as u8, &w[1].name))
    );
    assert_eq!(c.unit("DA_BaronNashor19").unwrap().slots, 2);
    let collab = c.trait_("DA_Collab19").unwrap();
    assert!(collab.lobby_dependent && !collab.unique);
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

#[test]
fn roles_map_from_the_raw_ids() {
    let cases = [
        (Some("DA_Role_MagicTank"), Role::Tank),
        (Some("DA_Role_AttackTank_Manaless"), Role::Tank),
        (Some("DA_Role_AttackFighter"), Role::Fighter),
        (Some("DA_Role_AttackAssassin"), Role::Assassin),
        (Some("DA_Role_MagicCaster"), Role::Caster),
        (Some("DA_Role_AttackMarksman"), Role::Carry),
        (Some("DA_Role_HybridSpecialist_Ammo"), Role::Specialist),
        (Some("DA_Role_AttackSpecialist_Time"), Role::Specialist),
        (Some("ADCarry"), Role::Carry),
        (Some("APTank"), Role::Tank),
        (Some("HReaper"), Role::Assassin),
        (Some("DA_Role_Mystery"), Role::Unknown),
        (Some(""), Role::Unknown),
        (None, Role::Unknown),
    ];
    for (raw, role) in cases {
        assert_eq!(Role::from_raw(raw), role, "{raw:?}");
    }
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
