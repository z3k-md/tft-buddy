//! Reads the app's data folder for the examples that query the ranked boards.

use std::path::Path;

use buddy_link::*;
use buddy_set::{ItemKind, SetPack, SetPackItem, SetPackTrait, SetPackUnit};

/// The folder's stats pack, boards and catalog.
pub fn load(folder: &Path) -> Result<(StatsPack, Boards, SetPack), Box<dyn std::error::Error>> {
    let stats = Cache::<StatsPack>::new(folder)
        .load()
        .ok_or("no stats pack")?
        .pack;
    let catalog = Cache::<SetPack>::new(folder)
        .load()
        .ok_or("no catalog")?
        .pack;
    let boards = BoardStore::new(folder.join(BoardStore::DIR), rules(&catalog))
        .load(
            stats.explorer.as_ref().ok_or("no board files")?,
            &Sample::default(),
        )
        .ok_or("the boards aren't all there")?;
    Ok((stats, boards, catalog))
}

fn rules(pack: &SetPack) -> CatalogRules {
    let recipe = |i: &SetPackItem| {
        let components = i.components.clone()?;
        Some(Recipe {
            item: i.id.clone(),
            components,
            completed: i.category == ItemKind::Completed,
        })
    };
    let emblem = |i: &SetPackItem| {
        let trait_id = i.r#trait.clone()?;
        let item = i.id.clone();
        (i.category == ItemKind::Emblem).then_some(Emblem { item, trait_id })
    };
    let champion = |u: &SetPackUnit| Champion {
        id: u.id.clone(),
        cost: u.cost,
        tank: u.role.as_deref().is_some_and(|r| r.contains("Tank")),
        trait_ids: u.traits.clone(),
    };
    let carriers = |id: &String| pack.units.iter().filter(|u| u.traits.contains(id)).count();
    let trait_ = |t: &SetPackTrait| Trait {
        id: t.id.clone(),
        name: t.name.clone(),
        breakpoints: t.breakpoints.clone(),
        unique: t.breakpoints == [1] && carriers(&t.id) <= 1,
        counts_stars: t.id == "DA_KDA19",
    };
    let of = |category| {
        let its = pack.items.iter().filter(move |i| i.category == category);
        its.map(|i| i.id.clone()).collect()
    };
    CatalogRules {
        recipes: pack.items.iter().filter_map(recipe).collect(),
        emblems: pack.items.iter().filter_map(emblem).collect(),
        artifacts: of(ItemKind::Artifact),
        radiants: of(ItemKind::Radiant),
        champions: pack.units.iter().map(champion).collect(),
        traits: pack.traits.iter().map(trait_).collect(),
    }
}
