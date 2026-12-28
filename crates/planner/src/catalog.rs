//! The catalog: every unit, trait and item the planner can use, with what the board, search and
//! tallies need. Rust builds it once at start and hands it to the UI (`planner_catalog`); it
//! doesn't change while the app runs.
//!
//! # How it's built
//!
//! The source is a [`SetPack`] (`buddy_link::contract`). The app picks the pack, the cached
//! server pack or the bundled `data/setpack.json`, in `src-tauri/src/setpack.rs`, and builds the
//! catalog with [`Catalog::from_setpack`]. [`Catalog::bundled_pack`] is the bundled pack,
//! compiled in with `include_str!`, so the planner works with no server at all.
//!
//! `SetPackUnit` carries `range: Option<u8>`, `footprint: u8` (default 1), `role: Option<String>`
//! (the game data's raw role id) and `planner_id: Option<u16>` (the TFT Team Planner id,
//! docs/team-codes.md), all `#[serde(default)]`, so older packs still parse.
//! [`Catalog::from_setpack`] then maps the pack field for field:
//!
//! - **units** keep the pack's id, name, base name, cost, traits and icon; `range` is copied,
//!   `slots` is the pack's `footprint` raised to at least 1, `role` is [`Role::from_raw`] of the raw
//!   string, and `planner_id` is copied. Sorted by cost, then name.
//! - **traits** keep id, name, breakpoints and icon; `unique` is true when exactly one catalog
//!   unit carries the trait and its breakpoints are `[1]` (so Collab, carried by Sona alone but
//!   with breakpoints `[3, 5]`, isn't); `lobby_dependent` is true for the ids in
//!   [`LOBBY_DEPENDENT`]; `kind` is Unique for a one-unit trait (breakpoints `[1]`, carried by
//!   at most one unit: Seraphine's Rising Star and Superstar, which she gains in a game, are
//!   carried by none), else Origin or Class from [`ORIGINS`] and [`CLASSES`], else none. Sorted by name.
//! - **items** keep id, name, icon and `components`; `kind` is the pack's `category`
//!   ([`ItemKind`] has the same six values), and `grants_trait` is the pack's `trait`. Sorted by
//!   kind (in [`ItemKind`] order), then name.
//! - **summons** are the entries of [`SUMMONS`] whose trait the pack has; each takes its trait's
//!   icon, since the pack has no art for them.
//! - `set` and `version` are the pack's.
//!
//! Ids are Riot's and irregular (`DA_Akali_TrueDamage19`, `TFT_Emblem_CHANGEME`): look things up
//! by id, never build an id from a name.

use std::collections::HashMap;

use buddy_link::contract::{ItemCategory, SetPack};
use serde::{Deserialize, Serialize};

/// The bundled pack's text, compiled in.
const BUNDLED_JSON: &str = include_str!("../../../data/setpack.json");

/// Trait ids whose members depend on the lobby (Set 19's Collab). Tallies count only the
/// contributions that don't (the units that list the trait themselves, and emblems), and the UI
/// marks the trait as lobby-dependent.
pub const LOBBY_DEPENDENT: &[&str] = &["DA_Collab19"];

/// Set 19's origins: its bands and genres. Every unit has one of these or a unique trait, and
/// some have two (Olaf: Rock and Pentakill). The set pack doesn't say which traits are origins
/// and which classes, so the browser's Origin and Class views read these two lists.
pub const ORIGINS: &[&str] = &[
    "DA_Collab19",
    "DA_DemonVision19", // Rock
    "DA_EDM19",
    "DA_GlitterBomb19", // Hyperpop
    "DA_Heartsteel19",
    "DA_Heavenscale19", // Gu Feng
    "DA_Illbeats19",
    "DA_IonicSpark19",
    "DA_Jazz19",
    "DA_KDA19",
    "DA_OceanSong19", // Beach Pop
    "DA_Pentakill19",
    "DA_RnB19",
    "DA_TrueDamage19",
    "DA_Virtuosos19", // Classical
];

/// Set 19's classes: what a unit does in a fight. See [`ORIGINS`].
pub const CLASSES: &[&str] = &[
    "DA_Arcanist19",
    "DA_Bodyguard19",
    "DA_Choreographer19",
    "DA_Encore19",
    "DA_Frontman19",
    "DA_Hitmaker19",
    "DA_Juggernaut19",
    "DA_Manager19",
    "DA_Mosher19", // Slayer
    "DA_Prodigy19",
    "DA_Renegade19",
    "DA_Swiftstriker19",
    "DA_Trickshot19",
];

/// Units a trait puts on the board once enough of its units are planned, which the set pack
/// leaves out: they're no champion (no shop, no cost, no traits). As (id, name, trait id, count,
/// empowers adjacent): Set 19's Rock summons the Infernal Idol (named just Idol) at 3, and Beach Pop gives the
/// Maracas at 3 and the Pan Flute at 5, instruments that empower the allies next to them.
pub const SUMMONS: &[(&str, &str, &str, u32, bool)] = &[
    (
        "TFT19_Demonvision_InfernalIdol",
        "Idol",
        "DA_DemonVision19",
        3,
        false,
    ),
    ("TFT19_Maracas", "Maracas", "DA_OceanSong19", 3, true),
    ("TFT19_Panflute", "Pan Flute", "DA_OceanSong19", 5, true),
];

/// The Training Dummy the augment The Tower gives.
pub const TOWER: &str = "DA_TheTower_TrainingDummy";

/// What else an augment gives, by (id, name): the plain Training Dummy (Piñata, Armor Stand,
/// Sacrificial Dummy, Dummify), the Tower's giant one, which grows with the player's health, and the
/// Golden Egg. They stand on the player's board and are
/// nothing to plan: no champion, no trait, no team slot. So they aren't in the [`Catalog`], and
/// Snapshot leaves them out.
pub const DUMMIES: [(&str, &str); 3] = [
    ("DA_TrainingDummy", "Training Dummy"),
    (TOWER, "The Tower"),
    ("TFT_GoldenEgg", "Golden Egg"),
];

/// Whether this unit is one of the [`DUMMIES`].
pub fn is_dummy(id: &str) -> bool {
    DUMMIES.iter().any(|(dummy, _)| *dummy == id)
}

/// Everything the planner can put on a board. Built by [`Catalog::from_setpack`].
///
/// Invariants: ids are unique within each list; every trait id a unit lists, and every
/// `grants_trait`, is in `traits`; every item in `components` is in `items`; `planner_id`s are
/// unique among the units that have one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// What a trait summons onto the board ([`SUMMONS`]), in that order.
    pub summons: Vec<CatalogSummon>,
}

impl Catalog {
    /// The catalog for a set pack, mapped as the [module docs](self) describe.
    pub fn from_setpack(pack: &SetPack) -> Catalog {
        let mut units: Vec<CatalogUnit> = pack
            .units
            .iter()
            .map(|u| CatalogUnit {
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
            })
            .collect();
        units.sort_by(|a, b| (a.cost, &a.name).cmp(&(b.cost, &b.name)));

        let mut carriers: HashMap<&str, usize> = HashMap::new();
        for u in &pack.units {
            for t in &u.traits {
                *carriers.entry(t.as_str()).or_default() += 1;
            }
        }
        let mut traits: Vec<CatalogTrait> = pack
            .traits
            .iter()
            .map(|t| {
                let carried = carriers.get(t.id.as_str()).copied().unwrap_or(0);
                CatalogTrait {
                    id: t.id.clone(),
                    name: t.name.clone(),
                    breakpoints: t.breakpoints.clone(),
                    unique: carried == 1 && t.breakpoints == [1],
                    kind: TraitKind::of(&t.id, carried <= 1 && t.breakpoints == [1]),
                    lobby_dependent: LOBBY_DEPENDENT.contains(&t.id.as_str()),
                    icon: t.icon.clone(),
                }
            })
            .collect();
        traits.sort_by(|a, b| a.name.cmp(&b.name));

        let mut items: Vec<CatalogItem> = pack
            .items
            .iter()
            .map(|i| CatalogItem {
                id: i.id.clone(),
                name: i.name.clone(),
                kind: ItemKind::from(i.category),
                components: i.components.clone().map(|(a, b)| [a, b]),
                grants_trait: i.r#trait.clone(),
                icon: i.icon.clone(),
            })
            .collect();
        items.sort_by(|a, b| (a.kind as u8, &a.name).cmp(&(b.kind as u8, &b.name)));

        let summons = SUMMONS
            .iter()
            .filter_map(|&(id, name, trait_id, count, empowers_adjacent)| {
                let t = traits.iter().find(|t| t.id == trait_id)?;
                Some(CatalogSummon {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    trait_id: trait_id.to_owned(),
                    count,
                    empowers_adjacent,
                    icon: t.icon.clone(),
                })
            })
            .collect();

        Catalog {
            set: pack.set,
            version: pack.version.clone(),
            units,
            traits,
            items,
            summons,
        }
    }

    /// The bundled set pack (`data/setpack.json`), parsed. Panics only if the file
    /// compiled into the binary doesn't parse, which a test rules out.
    pub fn bundled_pack() -> SetPack {
        serde_json::from_str(BUNDLED_JSON).expect("the bundled data/setpack.json parses")
    }

    /// The catalog of the bundled set pack.
    pub fn bundled() -> Catalog {
        Catalog::from_setpack(&Catalog::bundled_pack())
    }

    /// The unit with this id.
    pub fn unit(&self, id: &str) -> Option<&CatalogUnit> {
        self.units.iter().find(|u| u.id == id)
    }

    /// The trait with this id.
    pub fn trait_(&self, id: &str) -> Option<&CatalogTrait> {
        self.traits.iter().find(|t| t.id == id)
    }

    /// Whether this unit lists this trait as its own.
    pub(crate) fn lists(&self, unit_id: &str, trait_id: &str) -> bool {
        self.unit(unit_id)
            .is_some_and(|u| u.traits.iter().any(|t| t == trait_id))
    }

    /// The item with this id.
    pub fn item(&self, id: &str) -> Option<&CatalogItem> {
        self.items.iter().find(|i| i.id == id)
    }

    /// Whether an emblem grants this trait, so a plan can add one to it
    /// ([`crate::Plan::bonus_traits`]).
    pub fn has_emblem(&self, trait_id: &str) -> bool {
        self.items
            .iter()
            .any(|i| i.kind == ItemKind::Emblem && i.grants_trait.as_deref() == Some(trait_id))
    }

    /// The summon with this id.
    pub fn summon(&self, id: &str) -> Option<&CatalogSummon> {
        self.summons.iter().find(|s| s.id == id)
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Whether auto-placement puts the unit in the front rows (see [`crate::PlanEdit::Add`]):
    ///
    /// - tanks always;
    /// - fighters and assassins, the melee divers, unless their range is known to be 4 or more
    ///   (Set 19's Nidalee, a range-6 fighter, goes to the back). Assassins leap to the enemy's
    ///   back line whatever hex they start on, so the front is as good a start as any and keeps
    ///   the back corners for the carries;
    /// - specialists and units of unknown role when their range is known to be 1;
    /// - casters and carries never.
    pub fn front_liner(&self) -> bool {
        match self.role {
            Role::Tank => true,
            Role::Fighter | Role::Assassin => self.range.is_none_or(|r| r < 4),
            Role::Specialist | Role::Unknown => self.range.is_some_and(|r| r <= 1),
            Role::Caster | Role::Carry => false,
        }
    }
}

/// What a unit does in a fight, for auto-placement: tanks and fighters go to the front rows,
/// carries and casters to the back (the full rule is [`CatalogUnit::front_liner`]).
///
/// [`Role::from_raw`] maps the game data's role id. Set 19's look like
/// `DA_Role_<damage><role>[_<variant>]`: `DA_Role_MagicTank`, `DA_Role_AttackMarksman`,
/// `DA_Role_MagicTank_Manaless`, `DA_Role_HybridSpecialist_Ammo`. Everything up to `Role_` and
/// from the next `_` on is dropped, and the rest is matched by its suffix, so the damage prefix
/// (`Attack`, `Magic`, `Hybrid`, or older packs' `AD`, `AP`, `H`) doesn't matter: `…Tank` → Tank,
/// `…Fighter` → Fighter, `…Reaper` and `…Assassin` → Assassin, `…Caster` → Caster, `…Carry` and
/// `…Marksman` → Carry, `…Specialist` → Specialist; anything else, or no role, → Unknown. A role
/// string this enum doesn't know parses as Unknown too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Tank,
    Fighter,
    Assassin,
    Caster,
    Carry,
    Specialist,
    #[default]
    #[serde(other)]
    Unknown,
}

impl Role {
    /// The role for the game data's raw id (e.g. "DA_Role_MagicTank", "ADCarry"); see
    /// [`Role`].
    pub fn from_raw(raw: Option<&str>) -> Role {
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
        let Some(mut s) = raw else {
            return Role::Unknown;
        };
        if let Some(i) = s.find("Role_") {
            s = &s[i + "Role_".len()..];
        }
        let s = s.split('_').next().unwrap_or_default();
        SUFFIXES
            .iter()
            .find(|(suffix, _)| s.ends_with(suffix))
            .map_or(Role::Unknown, |&(_, role)| role)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Origin, class or unique; none for a trait [`ORIGINS`] and [`CLASSES`] don't list.
    pub kind: Option<TraitKind>,
    /// Membership depends on the lobby (see [`LOBBY_DEPENDENT`]).
    pub lobby_dependent: bool,
    pub icon: Option<String>,
}

/// What a trait is: an origin (a band or genre), a class (a fighting role), or a unit's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraitKind {
    Origin,
    Class,
    Unique,
}

impl TraitKind {
    /// The kind of the trait with this id: Unique for a one-unit trait, else from [`ORIGINS`]
    /// and [`CLASSES`].
    pub fn of(id: &str, one_unit: bool) -> Option<TraitKind> {
        if one_unit {
            Some(TraitKind::Unique)
        } else if ORIGINS.contains(&id) {
            Some(TraitKind::Origin)
        } else if CLASSES.contains(&id) {
            Some(TraitKind::Class)
        } else {
            None
        }
    }
}

/// A unit a trait summons onto the board (see [`SUMMONS`]). It stands on one hex, counts
/// toward no trait, isn't in team codes and never marks the shop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogSummon {
    /// The game data's id, e.g. "TFT19_Demonvision_InfernalIdol".
    pub id: String,
    pub name: String,
    /// The trait that summons it.
    pub trait_id: String,
    /// How many of the trait the plan needs for it to appear (counted as tallies count).
    pub count: u32,
    /// It empowers the allies on the hexes next to it (Beach Pop's instruments): it lands next
    /// to its trait's units ([`crate::plan`]'s summons) and the board shows its reach.
    #[serde(default)]
    pub empowers_adjacent: bool,
    /// The trait's icon: the pack has no art for summons.
    pub icon: Option<String>,
}

/// The kind of an item: the set pack's `category`, one to one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

impl From<ItemCategory> for ItemKind {
    fn from(c: ItemCategory) -> ItemKind {
        match c {
            ItemCategory::Component => ItemKind::Component,
            ItemCategory::Completed => ItemKind::Completed,
            ItemCategory::Radiant => ItemKind::Radiant,
            ItemCategory::Artifact => ItemKind::Artifact,
            ItemCategory::Emblem => ItemKind::Emblem,
            ItemCategory::Special => ItemKind::Special,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
