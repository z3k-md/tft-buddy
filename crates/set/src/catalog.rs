//! Every unit, trait and item the planner can use, built once at start from a [`SetPack`].
//!
//! Ids are Riot's and irregular (`DA_Akali_TrueDamage19`, `TFT_Emblem_CHANGEME`): look them up,
//! never build one from a name.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::pack::{SetPack, SetPackItem, SetPackTrait, SetPackUnit};
use crate::set19::{CLASSES, LOBBY_DEPENDENT, ORIGINS, SUMMONS, Summon};

/// Everything the planner can put on a board.
///
/// Ids are unique within each list; every trait id a unit lists, and every `grants_trait`, is in
/// `traits`; every item in `components` is in `items`; `planner_id`s are unique among the units
/// that have one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Catalog {
    /// The TFT set, e.g. 19.
    pub set: u32,
    /// The pack's Data Dragon version (e.g. "16.23.1"); shown in Settings.
    pub version: String,
    /// Sorted by cost, then name.
    pub units: Vec<CatalogUnit>,
    /// Sorted by name.
    pub traits: Vec<CatalogTrait>,
    /// Sorted by kind, then name.
    pub items: Vec<CatalogItem>,
    /// What the traits summon onto the board.
    pub summons: Vec<CatalogSummon>,
}

impl Catalog {
    pub fn from_setpack(pack: &SetPack) -> Catalog {
        let traits = traits(pack);
        Catalog {
            set: pack.set,
            version: pack.version.clone(),
            units: units(pack),
            items: items(pack),
            summons: summons(&traits),
            traits,
        }
    }

    /// The catalog of the bundled set pack.
    pub fn bundled() -> Catalog {
        Catalog::from_setpack(&SetPack::bundled())
    }

    pub fn unit(&self, id: &str) -> Option<&CatalogUnit> {
        self.units.iter().find(|u| u.id == id)
    }

    pub fn trait_(&self, id: &str) -> Option<&CatalogTrait> {
        self.traits.iter().find(|t| t.id == id)
    }

    pub fn item(&self, id: &str) -> Option<&CatalogItem> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn summon(&self, id: &str) -> Option<&CatalogSummon> {
        self.summons.iter().find(|s| s.id == id)
    }

    /// Whether this unit lists this trait as its own.
    pub fn lists(&self, unit_id: &str, trait_id: &str) -> bool {
        self.unit(unit_id)
            .is_some_and(|u| u.traits.iter().any(|t| t == trait_id))
    }

    /// The emblem that grants this trait, if one does.
    pub fn emblem(&self, trait_id: &str) -> Option<&CatalogItem> {
        let grants = |i: &&CatalogItem| i.grants_trait.as_deref() == Some(trait_id);
        self.items.iter().find(grants)
    }

    pub fn has_emblem(&self, trait_id: &str) -> bool {
        self.emblem(trait_id).is_some()
    }

    /// The unit with this Team Planner id.
    pub fn unit_by_planner_id(&self, planner_id: u16) -> Option<&CatalogUnit> {
        self.units.iter().find(|u| u.planner_id == Some(planner_id))
    }

    /// The set name team codes carry: `"TFTSet19"`.
    pub fn set_name(&self) -> String {
        format!("TFTSet{}", self.set)
    }
}

fn units(pack: &SetPack) -> Vec<CatalogUnit> {
    let unit = |u: &SetPackUnit| CatalogUnit {
        id: u.id.clone(),
        name: u.name.clone(),
        base_name: u.base_name.clone(),
        cost: u.cost,
        traits: u.traits.clone(),
        range: u.range,
        role: Role::from_raw(u.role.as_deref()),
        slots: u.footprint.max(1),
        planner_id: u.planner_id,
        icon: u.icon.clone(),
    };
    let mut units: Vec<CatalogUnit> = pack.units.iter().map(unit).collect();
    units.sort_by(|a, b| (a.cost, &a.name).cmp(&(b.cost, &b.name)));
    units
}

fn traits(pack: &SetPack) -> Vec<CatalogTrait> {
    let mut carriers: HashMap<&str, usize> = HashMap::new();
    for id in pack.units.iter().flat_map(|u| &u.traits) {
        *carriers.entry(id).or_default() += 1;
    }
    let trait_ = |t: &SetPackTrait| {
        // Collab is one unit's too, Sona's, but goes deeper.
        let one_tier = t.breakpoints == [1];
        // None carry those Seraphine gains in a game.
        let carriers = carriers.get(t.id.as_str()).copied().unwrap_or(0);
        CatalogTrait {
            id: t.id.clone(),
            name: t.name.clone(),
            breakpoints: t.breakpoints.clone(),
            unique: one_tier && carriers == 1,
            kind: if one_tier && carriers <= 1 {
                Some(TraitKind::Unique)
            } else {
                TraitKind::shared(&t.id)
            },
            lobby_dependent: LOBBY_DEPENDENT.contains(&t.id.as_str()),
            icon: t.icon.clone(),
        }
    };
    let mut traits: Vec<CatalogTrait> = pack.traits.iter().map(trait_).collect();
    traits.sort_by(|a, b| a.name.cmp(&b.name));
    traits
}

fn items(pack: &SetPack) -> Vec<CatalogItem> {
    let item = |i: &SetPackItem| CatalogItem {
        id: i.id.clone(),
        name: i.name.clone(),
        kind: i.category,
        components: i.components.clone(),
        grants_trait: i.r#trait.clone(),
        icon: i.icon.clone(),
    };
    let mut items: Vec<CatalogItem> = pack.items.iter().map(item).collect();
    items.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
    items
}

/// The summons of the traits the pack has.
fn summons(traits: &[CatalogTrait]) -> Vec<CatalogSummon> {
    let summon = |s: &Summon| {
        let by = traits.iter().find(|t| t.id == s.trait_id)?;
        Some(CatalogSummon {
            id: s.id.to_owned(),
            name: s.name.to_owned(),
            trait_id: s.trait_id.to_owned(),
            count: s.count,
            empowers_adjacent: s.empowers_adjacent,
            icon: by.icon.clone(),
        })
    };
    SUMMONS.iter().filter_map(summon).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct CatalogUnit {
    /// Riot's id, e.g. "DA_Jinx19".
    pub id: String,
    /// Display name, unique in the catalog, with variants told apart: "K/DA Akali",
    /// "True Damage Akali".
    pub name: String,
    /// The name on shop cards and nameplates, shared by variants: "Akali" for both Akalis.
    pub base_name: String,
    /// 1-7 (Set 19's Baron Nashor costs 7).
    pub cost: u8,
    /// Trait ids, in the pack's order.
    pub traits: Vec<String>,
    /// Attack range in hexes (1 is melee); `None` when the pack doesn't know.
    pub range: Option<u8>,
    pub role: Role,
    /// Team slots the unit takes, at least 1: 1 for nearly every unit, 2 for Baron Nashor. Every
    /// unit stands on one hex.
    pub slots: u8,
    /// The unit's id in the game's Team Planner codes (`0x001`-`0xfff`; Set 19 runs
    /// `0x3e9`-`0x44f`), read against this catalog's set only: ids are reused across sets.
    /// `None` when unknown; such a unit can't be exported in a team code.
    pub planner_id: Option<u16>,
    /// Data Dragon URL; the app serves it from its art cache.
    pub icon: Option<String>,
}

impl CatalogUnit {
    /// Whether it fights from the front rows. An assassin leaps to the enemy's back line whatever hex
    /// it starts on, so it goes where it takes no carry's corner. A fighter can have a carry's range
    /// (Nidalee's is 6), and a specialist can be anything: those go by their reach.
    pub fn front_liner(&self) -> bool {
        match self.role {
            Role::Tank => true,
            Role::Fighter | Role::Assassin => self.range.is_none_or(|r| r < 4),
            Role::Specialist | Role::Unknown => self.range.is_some_and(|r| r <= 1),
            Role::Caster | Role::Carry => false,
        }
    }
}

/// What a unit does in a fight. A role this enum doesn't know reads as Unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Tank,
    Fighter,
    Assassin,
    Caster,
    Carry,
    Specialist,
    #[serde(other)]
    Unknown,
}

impl Role {
    /// The game data's id is `DA_Role_<damage><role>[_<variant>]` (`DA_Role_MagicTank_Manaless`), or
    /// in older packs just `<damage><role>` (`ADCarry`): the role is what the middle ends with.
    fn from_raw(raw: Option<&str>) -> Role {
        const SUFFIXES: [(&str, Role); 8] = [
            ("Tank", Role::Tank),
            ("Fighter", Role::Fighter),
            ("Reaper", Role::Assassin),
            ("Assassin", Role::Assassin),
            ("Caster", Role::Caster),
            ("Carry", Role::Carry),
            ("Marksman", Role::Carry),
            ("Specialist", Role::Specialist),
        ];
        let raw = raw.unwrap_or_default();
        let named = raw.split_once("Role_").map_or(raw, |(_, named)| named);
        let role = named.split('_').next().unwrap_or_default();
        SUFFIXES
            .iter()
            .find(|(suffix, _)| role.ends_with(suffix))
            .map_or(Role::Unknown, |&(_, role)| role)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct CatalogTrait {
    /// Riot's id, e.g. "DA_IonicSpark19".
    pub id: String,
    pub name: String,
    /// Units needed for each tier, ascending and positive. A distinct unit counts once; an
    /// emblem counts once for a unit that doesn't already have the trait.
    pub breakpoints: Vec<u32>,
    /// Carried by exactly one unit, with breakpoints `[1]`: its own one-unit trait (e.g.
    /// "Freestyle").
    pub unique: bool,
    /// None for a trait of a set this app doesn't know.
    pub kind: Option<TraitKind>,
    /// Who has it depends on the lobby (Collab).
    pub lobby_dependent: bool,
    pub icon: Option<String>,
}

/// What a trait is: an origin (a band or genre), a class (a fighting role), or a unit's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TraitKind {
    Origin,
    Class,
    Unique,
}

impl TraitKind {
    /// The kind of a trait that isn't one unit's own.
    fn shared(id: &str) -> Option<TraitKind> {
        if ORIGINS.contains(&id) {
            Some(TraitKind::Origin)
        } else if CLASSES.contains(&id) {
            Some(TraitKind::Class)
        } else {
            None
        }
    }
}

/// A unit a trait puts on the board once enough of its units are planned. It's no champion: it
/// stands on one hex, counts toward no trait, isn't in team codes and never marks the shop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct CatalogSummon {
    /// The game data's id, e.g. "TFT19_Demonvision_InfernalIdol".
    pub id: String,
    pub name: String,
    /// The trait that summons it.
    pub trait_id: String,
    /// How many of the trait the plan needs for it to appear (counted as tallies count).
    pub count: u32,
    /// It empowers the allies on the hexes next to it (Beach Pop's instruments), so it lands next to
    /// its trait's units and the board shows its reach.
    #[serde(default)]
    pub empowers_adjacent: bool,
    /// The trait's icon: the pack has no art for summons.
    pub icon: Option<String>,
}

/// In the catalog's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Component,
    Completed,
    Radiant,
    Artifact,
    Emblem,
    /// Anything else: Tactician's Crown, set-mechanic items.
    Special,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct CatalogItem {
    /// Riot's id, e.g. "DA_InfinityEdge".
    pub id: String,
    pub name: String,
    pub kind: ItemKind,
    /// The two components a crafted item is made from; `None` when it isn't crafted.
    pub components: Option<[String; 2]>,
    /// The trait id an emblem grants; `None` for everything else.
    pub grants_trait: Option<String>,
    pub icon: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
