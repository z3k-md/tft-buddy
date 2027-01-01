//! What labelling leaves in the dataset, and what must never be dropped for it: a cut with a label or
//! a vote, one that is out to be labelled, a game with a mark. A game can be labelled while it's still
//! being collected.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::cuts::{cut_id, game_folder};

/// The file labelling leaves in a game's folder once any of its cuts is labelled.
pub const LABELLED_MARK: &str = ".labelled";
/// The file that keeps a game from being dropped, whatever is in it.
pub const KEEP_MARK: &str = ".keep";

/// The file whose presence in a match's folder holds the whole match out.
pub const HELD_OUT_MARK: &str = ".held-out";

/// Whether a cut is held out: its match's folder holds a [`HELD_OUT_MARK`].
pub fn is_held_out(png: &Path) -> bool {
    game_folder(png).is_some_and(|game| game.join(HELD_OUT_MARK).exists())
}

/// Whether a game's folder is marked never to be dropped.
pub fn is_spared(game: &Path) -> bool {
    let marks = [LABELLED_MARK, HELD_OUT_MARK, KEEP_MARK];
    marks.iter().any(|mark| game.join(mark).exists())
}

/// The cuts out in a round of labelling, by [`cut_id`]: a vote on one is still to come,
/// and it must be there to take it. Its packets are folders in the dataset's `.jobs`, each batch
/// a JSON with the `cuts` it asks about.
pub fn being_labelled(dataset: &Path) -> BTreeSet<String> {
    let files = |dir: &Path| {
        let entries = fs::read_dir(dir).into_iter().flatten().flatten();
        entries.map(|e| e.path()).collect::<Vec<_>>()
    };
    files(&dataset.join(".jobs"))
        .iter()
        .flat_map(|packet| files(packet))
        .filter(|f| f.extension().is_some_and(|x| x == "json"))
        .filter_map(|f| serde_json::from_str::<Value>(&fs::read_to_string(f).ok()?).ok())
        .filter_map(|batch| serde_json::from_value::<Vec<PathBuf>>(batch["cuts"].clone()).ok())
        .flatten()
        .map(|cut| cut_id(&cut))
        .collect()
}

/// Whether a cut, by its JSON, is out to be labelled (`asked`), or [`holds_label`].
pub fn protected(json: &Path, asked: &BTreeSet<String>) -> bool {
    asked.contains(&cut_id(json)) || holds_label(json)
}

/// Whether a cut's JSON holds a label or a vote, or can't be read (and so might).
pub fn holds_label(json: &Path) -> bool {
    let Ok(text) = fs::read_to_string(json) else {
        return json.exists();
    };
    serde_json::from_str::<Value>(&text).map_or(true, |j| {
        j.get("expect").is_some() || j.get("label").is_some()
    })
}

/// Whether any cut in a game's folder is [`protected`]; a folder that can't be read counts as one with
/// such a cut.
pub fn holds_protected(game: &Path, asked: &BTreeSet<String>) -> bool {
    let Ok(regions) = fs::read_dir(game) else {
        return true;
    };
    for region in regions {
        let Ok(region) = region else { return true };
        let path = region.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(files) = fs::read_dir(&path) else {
            return true;
        };
        for file in files {
            let Ok(file) = file else { return true };
            let p = file.path();
            if p.extension().is_some_and(|x| x == "json") && protected(&p, asked) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::scratch;

    #[test]
    fn a_marked_match_is_held_out_whole() {
        let (dir, png) = scratch("held");
        assert!(!is_held_out(&png));
        fs::write(dir.join("g").join(HELD_OUT_MARK), b"").unwrap();
        assert!(is_held_out(&png));
        assert!(is_held_out(&dir.join("g/timer/2.png")));
        assert!(!is_held_out(&dir.join("other/gold/1.png")));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn cuts_out_to_be_labelled_are_known_by_id() {
        let (dir, png) = scratch("jobs");
        assert!(being_labelled(&dir).is_empty(), "no packets");
        let packet = dir.join(".jobs/round-1");
        fs::create_dir_all(&packet).unwrap();
        let write = |file: PathBuf, text: String| fs::write(file, text).unwrap();
        // As the labelling tool writes them: the cuts by their JSON.
        let batch = json!({
            "seat": "one", "region": "gold",
            "cuts": [png.with_extension("json"), dir.join("g/timer/2.json")],
        });
        write(packet.join("01.json"), batch.to_string());
        let other = json!({ "cuts": [dir.join("h/stage/3.json")] });
        write(packet.join("02.json"), other.to_string());
        // Neither a batch: the round's seats, a batch cut short, its instructions.
        let seats = json!({ "seats": ["one"] });
        write(dir.join(".jobs/roster.json"), seats.to_string());
        write(packet.join("03.json"), r#"{"cuts": ["g/xp/4.js"#.into());
        write(packet.join("01.md"), "Read these".into());
        let ids = ["gold/1", "stage/3", "timer/2"].map(String::from);
        assert_eq!(being_labelled(&dir), BTreeSet::from(ids));
        let _ = fs::remove_dir_all(dir);
    }
}
