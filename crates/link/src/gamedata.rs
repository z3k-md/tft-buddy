//! The game's own text for the planner's tooltips: each trait's description and tier effects, each
//! champion's role and unlock condition, each item's stats and effect. It changes with every balance
//! patch, so it comes from an export of the game client's files rather than the set pack.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const METATFT: &str = "https://data.metatft.com";

/// Where [`METATFT`] has its export of a set's client files, in Community Dragon's record shapes.
pub fn metatft_path(set: u32) -> String {
    format!("/lookups/TFTSet{set}_latest_en_us.json")
}

/// A curve table row: `(column, value)` points, read at a column by linear interpolation.
pub type Curve = Vec<(f64, f64)>;

/// The game's tooltip text for one set, trimmed to what the planner shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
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
    #[serde(default)]
    pub items: Vec<ItemText>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct UnitText {
    pub id: String,
    pub role: Option<String>,
    /// Set for a champion that has to be unlocked in the game.
    pub unlock: Option<Unlock>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Unlock {
    /// The player level it needs, when it needs one.
    pub level: Option<u32>,
    /// The condition as the game words it, values filled in: "Only 1 champion in the 2 front rows
    /// of the battlefield." Several conditions are joined with " / ", as the game does.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ItemText {
    pub id: String,
    /// The line of stats it gives, a template like a trait's `desc`: values with stat icons.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stats: String,
    /// What it does, a template too.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub desc: String,
    /// The curve table rows the templates read, by the name they use.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub curves: BTreeMap<String, Curve>,
    /// What is known of the templates' `<TFTAttribute>` values, by attribute id. One that grows with
    /// the game's stages has a value for each.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, Vec<f64>>,
}

impl GameData {
    /// Trims MetaTFT's export of a set. Refuses a file that isn't one, or that describes another
    /// set than `set`.
    pub fn from_metatft(json: &[u8], set: u32, fetched_ms: u64) -> Result<GameData, String> {
        let raw: MetaTft =
            serde_json::from_slice(json).map_err(|e| format!("not game data: {e}"))?;
        let described = raw
            .metadata
            .as_ref()
            .and_then(|m| m.set.as_deref())
            .and_then(|s| s.trim_start_matches("TFTSet").parse::<u32>().ok());
        if described != Some(set) {
            return Err(format!("describes set {described:?}, not {set}"));
        }
        let traits = trimmed(raw.traits, SourceTrait::trim);
        let units = trimmed(raw.units, SourceUnit::trim);
        // A file whose records lost their ids would wipe the tooltips: refuse it.
        if traits.is_empty() || units.is_empty() {
            return Err("has no traits or units with ids".into());
        }
        Ok(GameData {
            set,
            release: raw.metadata.and_then(|m| m.release),
            source: "metatft".into(),
            fetched_ms,
            roles: raw.roles.unwrap_or_default(),
            traits,
            units,
            items: trimmed(raw.items, SourceItem::trim),
        })
    }

    pub fn trait_(&self, id: &str) -> Option<&TraitText> {
        self.traits.iter().find(|t| t.id == id)
    }

    pub fn unit(&self, id: &str) -> Option<&UnitText> {
        self.units.iter().find(|u| u.id == id)
    }
}

// The export's shapes, only the fields kept. Everything is optional: a field the source drops, or
// leaves null, costs that line of a tooltip, never the file.

#[derive(Deserialize)]
struct MetaTft {
    #[serde(rename = "_metadata")]
    metadata: Option<MetaTftMeta>,
    roles: Option<BTreeMap<String, String>>,
    traits: Option<Vec<SourceTrait>>,
    units: Option<Vec<SourceUnit>>,
    items: Option<Vec<SourceItem>>,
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
    effects: Option<Vec<SourceEffect>>,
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
    variables: Option<BTreeMap<String, serde_json::Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceItem {
    api_name: Option<String>,
    desc: Option<String>,
    stat_line: Option<String>,
    curve_values: Option<BTreeMap<String, Curve>>,
    curve_table: Option<BTreeMap<String, Curve>>,
    attribute_values: Option<BTreeMap<String, serde_json::Value>>,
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
    conditions: Option<Vec<SourceCondition>>,
}

#[derive(Deserialize)]
struct SourceCondition {
    text: Option<String>,
}

/// The records `trim` finds an id on.
fn trimmed<S, T>(records: Option<Vec<S>>, trim: fn(S) -> Option<T>) -> Vec<T> {
    records.into_iter().flatten().filter_map(trim).collect()
}

impl SourceTrait {
    /// `None` without an id.
    fn trim(self) -> Option<TraitText> {
        let mut curves = self.curve_table.unwrap_or_default();
        // The curve values are the trait's own rows; the table adds shared ones.
        curves.extend(self.curve_values.unwrap_or_default());
        let effects = self.effects.into_iter().flatten();
        Some(TraitText {
            id: self.api_name?,
            name: self.name.unwrap_or_default(),
            desc: self.desc.unwrap_or_default(),
            effects: effects.map(SourceEffect::trim).collect(),
            post_desc: self.post_tier_desc.unwrap_or_default(),
            curves,
            attributes: numbers(self.attribute_values),
        })
    }
}

/// The attributes that are lists of numbers.
fn numbers(values: Option<BTreeMap<String, serde_json::Value>>) -> BTreeMap<String, Vec<f64>> {
    let list = |v: &serde_json::Value| -> Option<Vec<f64>> {
        v.as_array()?
            .iter()
            .map(serde_json::Value::as_f64)
            .collect()
    };
    let values = values.unwrap_or_default().into_iter();
    values.filter_map(|(k, v)| Some((k, list(&v)?))).collect()
}

impl SourceItem {
    /// `None` without an id.
    fn trim(self) -> Option<ItemText> {
        let stats = self.stat_line.unwrap_or_default();
        let desc = self.desc.unwrap_or_default();
        let table = self.curve_table.unwrap_or_default();
        let mut attributes = numbers(self.attribute_values);
        let used: BTreeSet<&str> = attributes_in(&stats).chain(attributes_in(&desc)).collect();
        attributes.retain(|id, _| used.contains(id.as_str()));
        // The export can't work out damage that grows with the stage, but the item's table has it:
        // its one row that isn't the same throughout.
        let grows = only(table.values().filter(|c| c.iter().any(|p| p.1 != c[0].1)));
        let unknown = only(used.iter().filter(|id| !attributes.contains_key(**id)));
        if let (Some(curve), Some(&id)) = (grows, unknown) {
            attributes.insert(id.to_owned(), curve.iter().map(|p| p.1).collect());
        }
        // The game's row names ignore case. The export's don't, and where the two spellings differ it
        // reads another item's row: the item's own table goes first.
        let mut curves = self.curve_values.unwrap_or_default();
        for (row, curve) in &mut curves {
            if let Some((_, own)) = table
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(row))
            {
                curve.clone_from(own);
            }
        }
        Some(ItemText {
            id: self.api_name?,
            curves,
            attributes,
            stats,
            desc,
        })
    }
}

/// The one there is; `None` when there are more.
fn only<T>(mut all: impl Iterator<Item = T>) -> Option<T> {
    all.next().filter(|_| all.next().is_none())
}

/// The ids of a template's `<TFTAttribute>` tags.
fn attributes_in(template: &str) -> impl Iterator<Item = &str> {
    template.split("<TFTAttribute ").skip(1).filter_map(|tag| {
        let tag = tag.split_once('>')?.0;
        let at = tag.to_ascii_lowercase().find("attributeid=\"")?;
        tag[at..].split('"').nth(1)
    })
}

impl SourceEffect {
    fn trim(self) -> TraitEffect {
        let variables = self.variables.into_iter().flatten();
        TraitEffect {
            min_units: self.min_units.unwrap_or(0),
            max_units: self.max_units.unwrap_or(0),
            style: self.style.unwrap_or(0),
            desc: self.desc.unwrap_or_default(),
            variables: variables
                .filter_map(|(k, v)| Some((k, v.as_f64()?)))
                .collect(),
        }
    }
}

impl SourceUnit {
    /// `None` without an id.
    fn trim(self) -> Option<UnitText> {
        Some(UnitText {
            id: self.api_name?,
            role: self.role,
            unlock: self.unlock.and_then(SourceUnlock::trim),
        })
    }
}

impl SourceUnlock {
    /// The manual text when there is one, else every condition's. `None` when it says nothing and
    /// needs no level.
    fn trim(self) -> Option<Unlock> {
        let text = self
            .manual_conditions
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| {
                let texts: Vec<String> = self
                    .conditions
                    .into_iter()
                    .flatten()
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

    const EXPORT: &[u8] = br#"{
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
                      "conditions": [{ "text": "Board size 1" }] } },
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
    fn a_field_the_source_leaves_null_costs_that_line_alone() {
        let nulls = br#"{ "_metadata": { "set": "TFTSet19" }, "roles": null, "items": null,
          "traits": [
            { "apiName": "Bare", "name": null, "desc": null, "effects": null },
            { "apiName": "Tiers", "effects": [{ "minUnits": 2, "desc": null, "variables": null }] }
          ],
          "units": [{ "apiName": "U", "unlock": { "levelRequired": 8, "conditions": null } }] }"#;
        let gd = GameData::from_metatft(nulls, 19, 0).unwrap();
        assert!(gd.trait_("Bare").unwrap().effects.is_empty());
        assert_eq!(gd.trait_("Tiers").unwrap().effects[0].min_units, 2);
        let unlock = gd.unit("U").unwrap().unlock.as_ref().unwrap();
        assert_eq!((unlock.level, unlock.text.as_str()), (Some(8), ""));
    }

    #[test]
    fn an_items_values_come_from_its_own_table_and_grow_with_the_stage() {
        let items = br#"{ "_metadata": { "set": "TFTSet19" },
          "traits": [{ "apiName": "T" }], "units": [{ "apiName": "U" }],
          "items": [
            { "apiName": "Helm", "statLine": "<TFTCurveTable row=\"MR\"/>",
              "desc": "Gain <TFTCurveTable row=\"ArmorAndMR\"/>.",
              "curveValues": { "MR": [[1, 20]], "ArmorAndMR": [[1, 85]] },
              "curveTable": { "ArmorandMR": [[1, 35]], "Unread": [[1, 6]] } },
            { "apiName": "Bane", "statLine": null,
              "desc": "Deals <TFTAttribute attributeID=\"Calc1\"/> damage.",
              "curveValues": {}, "attributeValues": { "Other": [1, 1] },
              "curveTable": { "Damage": [[1, 175], [3, 275]], "Speed": [[1, 2], [8, 2]] } },
            { "apiName": "Hat", "desc": "Hats: <TFTAttribute attributeId=\"Stack\"/>",
              "curveTable": { "PerHat": [[1, 0.01]] } },
            { "desc": "No id" }
          ] }"#;
        let gd = GameData::from_metatft(items, 19, 0).unwrap();
        let [helm, bane, hat] = &gd.items[..] else {
            panic!("{:?}", gd.items);
        };
        let rows = [("ArmorAndMR", 35.0), ("MR", 20.0)];
        let rows = rows.map(|(row, v)| (row.to_owned(), vec![(1.0, v)]));
        assert_eq!(helm.curves, BTreeMap::from(rows));
        let damage = ("Calc1".to_owned(), vec![175.0, 275.0]);
        assert_eq!(bane.attributes, BTreeMap::from([damage]));
        assert!(hat.attributes.is_empty());
    }

    #[test]
    fn refuses_another_set_or_another_file() {
        assert!(GameData::from_metatft(EXPORT, 20, 0).is_err());
        assert!(GameData::from_metatft(b"{\"units\": []}", 19, 0).is_err());
        assert!(GameData::from_metatft(b"<html>", 19, 0).is_err());
        // Records without ids trim to nothing: not a usable file.
        let idless = br#"{ "_metadata": { "set": "TFTSet19" },
            "traits": [{ "name": "X" }], "units": [{ "role": null }] }"#;
        assert!(GameData::from_metatft(idless, 19, 0).is_err());
    }
}
