//! The set pack: every unit, trait and item of a set, as the catalog server's JSON spells them. The
//! server may add fields without breaking us; a change that would break us bumps [`SCHEMA`] on both
//! sides.
//!
//! Ids are Riot's (`DA_Jinx19`, `DA_InfinityEdge`, `DA_Bodyguard19`) and irregular: map a name to an
//! id through the [`SetPack`], never by building the id from the name.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::cache::{self, Cached};
use crate::client::{Client, LinkError};
use crate::files::write_json;

/// The contract version both sides speak (`SCHEMA` in contract.ts).
pub const SCHEMA: u32 = 1;

fn default_schema() -> u32 {
    SCHEMA
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetPackUnit {
    pub id: String,
    /// Display name, with variants told apart ("K/DA Akali").
    pub name: String,
    /// The name the game shows on shop cards and nameplates: "Akali" for both Akalis.
    pub base_name: String,
    pub cost: u8,
    /// Trait ids, the unit's own one-unit trait (`DA_AkaliKDA19_UniqueTrait`) included when it
    /// has one.
    pub traits: Vec<String>,
    pub icon: Option<String>,
    // Added for the team planner; defaulted so packs from before them still parse.
    /// Attack range in hexes, from the game data (1 melee, 4 most ranged units). `None` when the
    /// game data lacks the unit, or in an older pack.
    #[serde(default)]
    pub range: Option<u8>,
    /// The unit's size in the game data: 2 for Baron Nashor, 1 for everyone else. He stands on
    /// one hex and takes two team slots; the planner reads it as team slots.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemCategory {
    Component,
    Completed,
    Radiant,
    Artifact,
    Emblem,
    Special,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetPackItem {
    pub id: String,
    pub name: String,
    pub category: ItemCategory,
    /// The two components it is made from; `None` when it isn't crafted.
    pub components: Option<(String, String)>,
    /// Emblems: the trait they grant.
    pub r#trait: Option<String>,
    pub icon: Option<String>,
}

/// Every unit, trait and item of the set with its Riot id, names and icon URL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetPack {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub set: u32,
    /// Data Dragon version the names and icons come from. Changes after a patch.
    pub version: String,
    pub generated_ms: u64,
    pub units: Vec<SetPackUnit>,
    pub traits: Vec<SetPackTrait>,
    pub items: Vec<SetPackItem>,
}

/// A name folded for matching: lowercase letters and digits only, so "Tear Of The Goddess",
/// "tear of the goddess" and "Tear-of-the-Goddess" agree, as do "K/DA Akali" and "KDA Akali",
/// and "Kai'Sa" and "Kaisa". Two names that fold the same are the same name.
pub fn name_key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// What the cache file holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CachedPack {
    /// The ETag the server sent with it, quotes included.
    pub etag: Option<String>,
    /// When it was last confirmed current (fetched, or answered 304), Unix ms.
    pub fetched_ms: u64,
    pub pack: SetPack,
}

impl Cached for CachedPack {
    const WHAT: &str = "set pack cache";
    const ROUTE: &str = "GET /api/setpack";
    const SCHEMA: u32 = SCHEMA;

    fn schema(&self) -> u32 {
        self.pack.schema
    }

    fn etag(&self) -> Option<&str> {
        self.etag.as_deref()
    }

    fn confirm(&mut self, now_ms: u64) {
        self.fetched_ms = now_ms;
    }
}

pub struct SetPackCache {
    path: PathBuf,
}

impl SetPackCache {
    /// The cache file's name inside the app's cache directory.
    pub const FILE: &str = "setpack.json";

    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The cached pack; `None` when there is none, it can't be read, or it was written under
    /// another contract version.
    pub fn load(&self) -> Option<CachedPack> {
        cache::load(&self.path)
    }

    /// Writes whole or not at all.
    pub fn store(&self, cached: &CachedPack) -> io::Result<()> {
        write_json(&self.path, cached)
    }

    /// Asks the server for a newer pack than the cached one and stores what comes back. Returns
    /// the pack now current and whether it is new; a pack that couldn't be written is still
    /// returned.
    pub fn refresh(&self, client: &Client) -> Result<(CachedPack, bool), LinkError> {
        cache::refresh(
            &self.path,
            self.load(),
            |etag| client.setpack(etag),
            |pack, etag, fetched_ms| {
                Ok(CachedPack {
                    etag,
                    fetched_ms,
                    pack,
                })
            },
        )
    }
}
