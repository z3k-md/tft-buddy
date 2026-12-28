//! The game's own text for the planner's tooltips: each trait's description and tier effects,
//! each champion's role and unlock condition. The set pack carries names and icons only; this
//! text changes with every balance patch, so it comes from an export of the game client's files.
//!
//! [`GameData`] is the trimmed form the app bundles (`data/gamedata.json`), caches and sends to
//! the planner, which renders its templates. [`GameData::from_metatft`] trims MetaTFT's public
//! export of the client files (`data.metatft.com/lookups/TFTSet<N>_latest_en_us.json`), which
//! uses Community Dragon's record shapes. Community Dragon itself has published nothing for
//! Set 19 yet.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Where the live game data comes from for a set: a plain GET, nothing about the user goes with it.
pub fn metatft_url(set: u32) -> String {
    format!("https://data.metatft.com/lookups/TFTSet{set}_latest_en_us.json")
}

/// A curve table row: `(column, value)` points, read at a column by linear interpolation.
pub type Curve = Vec<(f64, f64)>;

/// The game's tooltip text for one set, trimmed to what the planner shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameData {
    pub set: u32,
    /// The game build it describes ("rls-19.2.0.6144448..."), when the source says.
    pub release: Option<String>,
    /// Where it came from: "metatft".
    pub source: String,
    /// When it was downloaded, Unix ms.
    pub fetched_ms: u64,
    /// Role id ("DA_Role_MagicFighter") → the name the game shows ("Magic Fighter").
    pub roles: BTreeMap<String, String>,
    pub traits: Vec<TraitText>,
    pub units: Vec<UnitText>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraitText {
    pub id: String,
    pub name: String,
    /// The description template: tags like `<TFTCurveTable row=".." column="1"/>` read `curves`.
    pub desc: String,
    pub effects: Vec<TraitEffect>,
    /// Text the game shows under the tiers (what a summon scales with, a keyword's rules).
    #[serde(default)]
    pub post_desc: String,
    /// The trait's curve table rows by name.
    pub curves: BTreeMap<String, Curve>,
    /// `<TFTAttribute>` values the export could resolve without a game, by attribute id: one
    /// per star level.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraitEffect {
    pub min_units: u32,
    pub max_units: u32,
    /// Riot's style for the tier: 1 bronze, 2 silver, 3 unique, 4 gold, 5 prismatic.
    pub style: u8,
    /// The tier's line, a template like `desc`.
    pub desc: String,
    /// Community Dragon's `@Name@` values, when the source gives them instead of curves.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variables: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitText {
    pub id: String,
    pub role: Option<String>,
    /// Set for a champion that has to be unlocked in the game.
    pub unlock: Option<Unlock>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unlock {
    /// The player level it needs, when it needs one.
    pub level: Option<u32>,
    /// The condition as the game words it, values filled in: "Only 1 champion in the 2 front rows
    /// of the battlefield." Several conditions are joined with " / ", as the game does.
    pub text: String,
}

impl GameData {
    /// Trims MetaTFT's export of a set. Refuses a file that isn't one, or that describes another
    /// set than `set`.
    pub fn from_metatft(json: &str, set: u32, fetched_ms: u64) -> Result<GameData, String> {
        let raw: MetaTft = serde_json::from_str(json).map_err(|e| format!("not game data: {e}"))?;
        let described = raw
            .metadata
            .as_ref()
            .and_then(|m| m.set.as_deref())
            .and_then(|s| s.trim_start_matches("TFTSet").parse::<u32>().ok());
        if described != Some(set) {
            return Err(format!("describes set {described:?}, not {set}"));
        }
        if raw.traits.is_empty() || raw.units.is_empty() {
            return Err("has no traits or units".into());
        }
        let traits: Vec<TraitText> = raw
            .traits
            .into_iter()
            .filter_map(SourceTrait::trim)
            .collect();
        let units: Vec<UnitText> = raw.units.into_iter().filter_map(SourceUnit::trim).collect();
        // A file whose records lost their ids would wipe the tooltips: refuse it.
        if traits.is_empty() || units.is_empty() {
            return Err("has no traits or units with ids".into());
        }
        Ok(GameData {
            set,
            release: raw.metadata.and_then(|m| m.release),
            source: "metatft".into(),
            fetched_ms,
            roles: raw.roles,
            traits,
            units,
        })
    }

    pub fn trait_(&self, id: &str) -> Option<&TraitText> {
        self.traits.iter().find(|t| t.id == id)
    }

    pub fn unit(&self, id: &str) -> Option<&UnitText> {
        self.units.iter().find(|u| u.id == id)
    }
}

// The export's shapes, only the fields kept. Everything is optional: a field the source drops
// costs that line of a tooltip, never the file.

#[derive(Deserialize)]
struct MetaTft {
    #[serde(rename = "_metadata")]
    metadata: Option<MetaTftMeta>,
    #[serde(default)]
    roles: BTreeMap<String, String>,
    #[serde(default)]
    traits: Vec<SourceTrait>,
    #[serde(default)]
    units: Vec<SourceUnit>,
}

#[derive(Deserialize)]
struct MetaTftMeta {
    set: Option<String>,
    release: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceTrait {
    api_name: Option<String>,
    name: Option<String>,
    desc: Option<String>,
    #[serde(default)]
    effects: Vec<SourceEffect>,
    post_tier_desc: Option<String>,
    curve_values: Option<BTreeMap<String, Curve>>,
    curve_table: Option<BTreeMap<String, Curve>>,
    /// Anything but a list of numbers is skipped.
    attribute_values: Option<BTreeMap<String, serde_json::Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceEffect {
    min_units: Option<u32>,
    max_units: Option<u32>,
    style: Option<u8>,
    desc: Option<String>,
    #[serde(default)]
    variables: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceUnit {
    api_name: Option<String>,
    role: Option<String>,
    unlock: Option<SourceUnlock>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceUnlock {
    level_required: Option<u32>,
    #[serde(rename = "manual_conditions")]
    manual_conditions: Option<String>,
    #[serde(default)]
    conditions: Vec<SourceCondition>,
}

#[derive(Deserialize)]
struct SourceCondition {
    text: Option<String>,
}

impl SourceTrait {
    /// The trait as the planner shows it; `None` without an id.
    fn trim(self) -> Option<TraitText> {
        let mut curves = self.curve_table.unwrap_or_default();
        // The curve values are the trait's own rows; the table adds shared ones.
        curves.extend(self.curve_values.unwrap_or_default());
        Some(TraitText {
            id: self.api_name?,
            name: self.name.unwrap_or_default(),
            desc: self.desc.unwrap_or_default(),
            effects: self.effects.into_iter().map(SourceEffect::trim).collect(),
            post_desc: self.post_tier_desc.unwrap_or_default(),
            curves,
            attributes: self
                .attribute_values
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(k, v)| {
                    let values: Option<Vec<f64>> = v
                        .as_array()?
                        .iter()
                        .map(serde_json::Value::as_f64)
                        .collect();
                    Some((k, values?))
                })
                .collect(),
        })
    }
}

impl SourceEffect {
    fn trim(self) -> TraitEffect {
        TraitEffect {
            min_units: self.min_units.unwrap_or(0),
            max_units: self.max_units.unwrap_or(0),
            style: self.style.unwrap_or(0),
            desc: self.desc.unwrap_or_default(),
            variables: self
                .variables
                .into_iter()
                .filter_map(|(k, v)| Some((k, v.as_f64()?)))
                .collect(),
        }
    }
}

impl SourceUnit {
    /// The unit's role and unlock; `None` without an id.
    fn trim(self) -> Option<UnitText> {
        Some(UnitText {
            id: self.api_name?,
            role: self.role,
            unlock: self.unlock.and_then(SourceUnlock::trim),
        })
    }
}

impl SourceUnlock {
    /// The condition as the game words it: the manual text when there is one, else every
    /// condition's text joined with " / ". `None` when it says nothing and needs no level.
    fn trim(self) -> Option<Unlock> {
        let text = self
            .manual_conditions
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| {
                let texts: Vec<String> = self
                    .conditions
                    .into_iter()
                    .filter_map(|c| c.text)
                    .filter(|t| !t.is_empty())
                    .collect();
                texts.join(" / ")
            });
        (!text.is_empty() || self.level_required.is_some()).then_some(Unlock {
            level: self.level_required,
            text,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPORT: &str = r#"{
      "_metadata": { "set": "TFTSet19", "release": "rls-19.2" },
      "roles": { "DA_Role_MagicFighter": "Magic Fighter" },
      "traits": [{
        "apiName": "DA_Virtuosos19", "name": "Classical",
        "desc": "Gain <TFTCurveTable row=\"DA\" column=\"1\"/>.",
        "effects": [{ "minUnits": 2, "maxUnits": 3, "style": 1, "desc": "(2) x", "variables": {} }],
        "curveValues": { "DA": [[0, 0], [1, 0.08]] },
        "curveTable": { "DA": [[0, 0]], "Other": [[0, 6]] },
        "postTierDesc": "<rules>Captivate: charmed.</>",
        "attributeValues": { "TFTCalculationAttributes.GenericCalc1": [0.7, 0.7] },
        "units": [{ "unit": "DA_Jhin19" }]
      }],
      "units": [
        { "apiName": "DA_Vladimir19", "role": "DA_Role_MagicFighter",
          "unlock": { "levelRequired": 8, "manual_conditions": "Only 1 champion.",
                      "conditions": [{ "text": "Only 1 champion." }] } },
        { "apiName": "DA_Rakan19", "role": null,
          "unlock": { "conditions": [{ "text": "Win 4" }, { "text": "Lose 3" }] } },
        { "apiName": "DA_Jhin19", "role": "DA_Role_AttackMarksman", "stats": { "hp": 1 } }
      ]
    }"#;

    #[test]
    fn trims_an_export_to_the_tooltip_text() {
        let gd = GameData::from_metatft(EXPORT, 19, 7).unwrap();
        assert_eq!(gd.release.as_deref(), Some("rls-19.2"));
        assert_eq!(gd.roles["DA_Role_MagicFighter"], "Magic Fighter");
        let t = gd.trait_("DA_Virtuosos19").unwrap();
        assert_eq!(t.name, "Classical");
        assert_eq!(t.effects[0].min_units, 2);
        // The trait's own values win over the shared table; the table's other rows stay.
        assert_eq!(t.curves["DA"], vec![(0.0, 0.0), (1.0, 0.08)]);
        assert_eq!(t.curves["Other"], vec![(0.0, 6.0)]);
        assert_eq!(t.post_desc, "<rules>Captivate: charmed.</>");
        assert_eq!(
            t.attributes["TFTCalculationAttributes.GenericCalc1"],
            vec![0.7, 0.7]
        );
        let v = gd.unit("DA_Vladimir19").unwrap().unlock.as_ref().unwrap();
        assert_eq!((v.level, v.text.as_str()), (Some(8), "Only 1 champion."));
        let r = gd.unit("DA_Rakan19").unwrap().unlock.as_ref().unwrap();
        assert_eq!((r.level, r.text.as_str()), (None, "Win 4 / Lose 3"));
        assert!(gd.unit("DA_Jhin19").unwrap().unlock.is_none());
    }

    #[test]
    fn round_trips_through_its_own_json() {
        let gd = GameData::from_metatft(EXPORT, 19, 7).unwrap();
        let again: GameData = serde_json::from_str(&serde_json::to_string(&gd).unwrap()).unwrap();
        assert_eq!(again, gd);
    }

    #[test]
    fn refuses_another_set_or_another_file() {
        assert!(GameData::from_metatft(EXPORT, 20, 0).is_err());
        assert!(GameData::from_metatft("{\"units\": []}", 19, 0).is_err());
        assert!(GameData::from_metatft("<html>", 19, 0).is_err());
        // Records without ids trim to nothing: not a usable file.
        let idless = r#"{ "_metadata": { "set": "TFTSet19" },
            "traits": [{ "name": "X" }], "units": [{ "role": null }] }"#;
        assert!(GameData::from_metatft(idless, 19, 0).is_err());
    }
}
