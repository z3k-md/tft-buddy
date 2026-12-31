//! What the set pack doesn't say of Set 19.

/// Traits whose members depend on the lobby. Tallies count only the units that list one
/// themselves, and emblems.
pub(crate) const LOBBY_DEPENDENT: &[&str] = &["DA_Collab19"];

/// The trait that counts its champions' stars, not the champions: K/DA.
pub const STAR_COUNTED: &str = "DA_KDA19";

/// The bands and genres. Every unit has one of these or a trait of its own, and some have two.
pub(crate) const ORIGINS: &[&str] = &[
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

/// What a unit does in a fight.
pub(crate) const CLASSES: &[&str] = &[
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

/// See [`crate::CatalogSummon`].
pub(crate) struct Summon {
    pub id: &'static str,
    pub name: &'static str,
    pub trait_id: &'static str,
    pub count: u32,
    pub empowers_adjacent: bool,
}

pub(crate) const SUMMONS: &[Summon] = &[
    Summon {
        id: "TFT19_Demonvision_InfernalIdol",
        name: "Idol",
        trait_id: "DA_DemonVision19",
        count: 3,
        empowers_adjacent: false,
    },
    Summon {
        id: "TFT19_Maracas",
        name: "Maracas",
        trait_id: "DA_OceanSong19",
        count: 3,
        empowers_adjacent: true,
    },
    Summon {
        id: "TFT19_Panflute",
        name: "Pan Flute",
        trait_id: "DA_OceanSong19",
        count: 5,
        empowers_adjacent: true,
    },
];

/// The Training Dummy the augment The Tower gives. It grows with the player's health.
pub const TOWER: &str = "DA_TheTower_TrainingDummy";

/// What else an augment puts on the player's board. There's nothing of them to plan, so they aren't
/// in the [`Catalog`](crate::Catalog): no champion, no trait, no team slot.
pub const DUMMIES: [&str; 3] = [
    // Piñata, Armor Stand, Sacrificial Dummy and Dummify give this one.
    "DA_TrainingDummy",
    TOWER,
    "TFT_GoldenEgg",
];

pub fn is_dummy(id: &str) -> bool {
    DUMMIES.contains(&id)
}
