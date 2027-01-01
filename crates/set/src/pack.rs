//! The set pack: every unit, trait and item of a set, as the catalog server's JSON has them. The
//! server may add fields without breaking us; a change that would break us bumps
//! [`SetPack::SCHEMA`] on both sides.

use serde::{Deserialize, Serialize};

use crate::catalog::ItemKind;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetPack {
    #[serde(default = "schema")]
    pub schema: u32,
    pub set: u32,
    /// Data Dragon version the names and icons come from. Changes after a patch.
    pub version: String,
    pub generated_ms: u64,
    pub units: Vec<SetPackUnit>,
    pub traits: Vec<SetPackTrait>,
    pub items: Vec<SetPackItem>,
}

impl SetPack {
    pub const SCHEMA: u32 = 1;

    /// The pack compiled into the app, so it works with no server at all.
    pub fn bundled() -> SetPack {
        serde_json::from_str(include_str!("../../../data/setpack.json"))
            .expect("the bundled data/setpack.json parses")
    }

    /// Whether it is for a later set than `other`, or for the same set and built later. A server
    /// still on the last set can't undo an update that brought the next one, however recently it
    /// built its pack.
    pub fn newer_than(&self, other: &SetPack) -> bool {
        (self.set, self.generated_ms) > (other.set, other.generated_ms)
    }
}

fn schema() -> u32 {
    SetPack::SCHEMA
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetPackUnit {
    pub id: String,
    /// Display name, with variants told apart ("K/DA Akali").
    pub name: String,
    /// The name the game shows on shop cards and nameplates: "Akali" for both Akalis.
    pub base_name: String,
    pub cost: u8,
    /// Trait ids, the unit's own one-unit trait (`DA_Akali_TrueDamage19_UniqueTrait`) included when
    /// it has one.
    pub traits: Vec<String>,
    pub icon: Option<String>,
    // Added for the team planner; defaulted so packs from before them still parse.
    /// Attack range in hexes. `None` when the game data lacks the unit.
    #[serde(default)]
    pub range: Option<u8>,
    /// The unit's size in the game data: 2 for Baron Nashor, who stands on one hex and takes two
    /// team slots, and 1 for everyone else.
    #[serde(default = "one_hex")]
    pub footprint: u8,
    /// The game data's raw role id, e.g. `DA_Role_AttackMarksman` or `DA_Role_MagicTank`.
    #[serde(default)]
    pub role: Option<String>,
    /// The unit's id in TFT's Team Planner codes (`0x3e9` is 1001).
    #[serde(default)]
    pub planner_id: Option<u16>,
}

fn one_hex() -> u8 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetPackTrait {
    pub id: String,
    pub name: String,
    /// Units needed for each tier, ascending. Emblems add one each.
    pub breakpoints: Vec<u32>,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetPackItem {
    pub id: String,
    pub name: String,
    #[serde(with = "Category")]
    pub category: ItemKind,
    /// The two components it is made from; `None` when it isn't crafted.
    pub components: Option<[String; 2]>,
    /// Emblems: the trait they grant.
    pub r#trait: Option<String>,
    pub icon: Option<String>,
}

/// [`ItemKind`] as the server spells it, capitalised.
#[derive(Serialize, Deserialize)]
#[serde(remote = "ItemKind")]
enum Category {
    Component,
    Completed,
    Radiant,
    Artifact,
    Emblem,
    Special,
}
