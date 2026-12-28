//! The ranked boards end to end: the server's own board files, read from a fake server and from disk,
//! hold what the server says they do (its `contract/boards.ts` wrote both), and Explorer answers
//! from them.

mod common;

use std::collections::BTreeMap;
use std::sync::LazyLock;

use buddy_link::*;
use common::*;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Expected {
    explorer: ExplorerFiles,
    selections: Vec<Selection>,
}

/// What the server's own Explorer answers for `terms`, `unit:<id>` and `item:<id>`.
#[derive(Deserialize)]
struct Selection {
    terms: Vec<String>,
    answer: Value,
}

fn expected() -> Expected {
    serde_json::from_str(&fixture("contract/boards/expected.json")).unwrap()
}

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(fixture_path("contract/boards").join(name)).unwrap()
}

fn reply(name: &str) -> Reply {
    file_reply(&bytes(name))
}

/// The server's boards, read from a copy: loading deletes a file it can't read.
static BOARDS: LazyLock<Boards> = LazyLock::new(|| {
    let (dir, files) = (temp_dir("boards-fixture"), expected().explorer);
    for name in files.boards.iter().chain([&files.comps]) {
        std::fs::write(dir.join(name), bytes(name)).unwrap();
    }
    BoardStore::new(dir, rules()).load(&files).unwrap()
});

/// Champions, and items to hold, as `unit:<id>` and `item:<id>`; `part:<id>` is a component.
fn holding(terms: &[&str]) -> Holding {
    let mut held = Holding::default();
    for term in terms {
        let (kind, id) = term.split_once(':').unwrap();
        match kind {
            "unit" => &mut held.units,
            "item" => &mut held.items,
            _ => &mut held.components,
        }
        .push(id.to_owned());
    }
    held
}

fn rules() -> ItemRules {
    let parts = ["Iron", "Wood", "Silk"];
    let recipes = ["Sword", "Bow", "Rod"]
        .iter()
        .enumerate()
        .map(|(at, item)| Recipe {
            item: (*item).into(),
            components: [parts[at].into(), parts[(at + 1) % 3].into()],
            completed: true,
        })
        .collect();
    ItemRules {
        recipes,
        emblems: vec!["Jazz_Emblem".into()],
    }
}

#[test]
fn the_boards_hold_what_the_server_says() {
    let boards = &*BOARDS;
    assert!(boards.len() > 1000);
    for Selection { terms, answer } in expected().selections {
        let terms: Vec<&str> = terms.iter().map(String::as_str).collect();
        let ours = boards.explore(&holding(&terms)).unwrap();
        assert_eq!(ours.boards, answer["overall"]["games"], "{terms:?}");
        // Explorer lists comps with a hundred such boards, which here all hold it often enough.
        let listed = ours.comps.iter().map(|c| (c.key.as_str(), c.games.into()));
        let theirs = answer["comps"].as_array().unwrap().iter();
        let theirs = theirs.map(|c| (c["key"].as_str().unwrap(), c["games"].as_u64().unwrap()));
        assert_eq!(
            listed.collect::<BTreeMap<&str, u64>>(),
            theirs.filter(|(_, games)| *games >= 100).collect(),
            "{terms:?}"
        );
    }
}

#[test]
fn a_selection_holds_at_most_twelve_things_and_eight_components() {
    let boards = &*BOARDS;
    let ask = |terms: Vec<&str>| boards.explore(&holding(&terms));
    assert!(ask(vec!["unit:A1"; 12]).is_ok());
    assert_eq!(ask(vec!["unit:A1"; 13]), Err(TooMany));
    assert!(ask(vec!["part:Iron"; 8]).is_ok());
    assert_eq!(ask(vec!["part:Iron"; 9]), Err(TooMany));
    assert_eq!(
        TooMany.to_string(),
        "Explorer takes at most 12 picks, 8 of them components."
    );
}

/// What Explorer answers for a few selections, kept in `explorer.json` so types.check.ts holds the
/// UI to its shape. `BLESS=1 cargo test -p buddy-link --test boards` rewrites it after a
/// deliberate change.
#[test]
fn the_explorer_fixture_is_what_explorer_answers() {
    let boards = &*BOARDS;
    let cases: [&[&str]; 4] = [
        &[],
        &["item:Sword", "part:Wood", "part:Silk", "part:Iron"],
        &["unit:A1", "item:Jazz_Emblem"],
        &["unit:A1", "unit:B1", "item:Sword"],
    ];
    let now: Vec<_> = cases
        .iter()
        .map(|terms| boards.explore(&holding(terms)).unwrap())
        .collect();
    assert!(!now[1].comps[0].crafted.is_empty() && !now[3].drops.is_empty());
    kept("explorer.json", &now);
}

/// A comp opened up and picked from, and the emblem split, kept in `comp_views.json` and
/// `emblem_split.json` as `explorer.json` is.
#[test]
fn the_comp_fixtures_are_what_the_boards_answer() {
    let boards = &*BOARDS;
    let comp = &boards.explore(&holding(&[])).unwrap().comps[0];
    let open = |emblem: Option<&str>, adds: Vec<String>| {
        let ask = CompAsk {
            key: comp.key.clone(),
            lineup: comp.lineup.as_ref().unwrap().unit_ids.clone(),
            emblem: emblem.map(String::from),
            adds,
            ..CompAsk::default()
        };
        boards.open_comp(&ask).unwrap()
    };
    let plain = open(None, vec![]);
    assert!(!plain.emblems.is_empty() && !plain.components.is_empty());
    let next: Vec<String> = plain
        .adds
        .iter()
        .map(|a| a.units[0].unit_id.clone())
        .collect();
    kept(
        "comp_views.json",
        &vec![open(Some("Jazz_Emblem"), next), plain],
    );
    kept("emblem_split.json", &boards.emblem_split());
}

#[test]
fn a_sync_fetches_only_new_files_and_drops_old_ones() {
    let files = expected().explorer;
    let dir = temp_dir("boards-sync");
    let store = BoardStore::new(&dir, rules());
    assert!(store.load(&files).is_none());
    // Two files are here already, one of them no longer listed.
    std::fs::write(dir.join(&files.boards[0]), bytes(&files.boards[0])).unwrap();
    std::fs::write(dir.join("boards-0-old.bin"), b"old").unwrap();

    let missing: Vec<_> = files.boards[1..].iter().chain([&files.comps]).collect();
    let fake = Fake::start(missing.iter().map(|name| reply(name)).collect());
    let boards = store.sync(&fake.client(), &files).unwrap();
    assert_eq!(boards.len(), BOARDS.len());
    for name in &missing {
        assert_eq!(fake.next().target, format!("/api/boards/{name}"));
    }
    assert!(!dir.join("boards-0-old.bin").exists());
    // Now offline.
    assert_eq!(store.load(&files).unwrap().len(), boards.len());
}

#[test]
fn a_dropped_connection_is_tried_once_more() {
    let files = expected().explorer;
    let names: Vec<_> = files.boards.iter().chain([&files.comps]).collect();
    let mut replies = vec![Reply::Dropped];
    replies.extend(names.iter().map(|name| reply(name)));
    let store = BoardStore::new(temp_dir("boards-dropped"), rules());
    let boards = store.sync(&Fake::start(replies).client(), &files).unwrap();
    assert_eq!(boards.len(), BOARDS.len());

    let dropped = Fake::start(vec![Reply::Dropped, Reply::Dropped]);
    let store = BoardStore::new(temp_dir("boards-dropped-twice"), rules());
    assert!(matches!(
        store.sync(&dropped.client(), &files),
        Err(LinkError::Unreachable { .. })
    ));
}

#[test]
fn a_failed_or_damaged_download_keeps_what_was_there() {
    let files = expected().explorer;
    let dir = temp_dir("boards-damaged");
    let store = BoardStore::new(&dir, rules());
    std::fs::write(dir.join("boards-0-old.bin"), b"old").unwrap();
    let cut = bytes(&files.boards[1]);
    let fake = Fake::start(vec![
        reply(&files.boards[0]),
        file_reply(&cut[..cut.len() / 2]),
        json_reply("404 Not Found", r#"{"error":"No such board file."}"#),
    ]);
    let client = fake.client();
    assert!(matches!(
        store.sync(&client, &files),
        Err(LinkError::Decode(_))
    ));
    assert!(!dir.join(&files.boards[1]).exists());
    // The good one was kept, so the next try starts at the bad one.
    assert!(matches!(
        store.sync(&client, &files),
        Err(LinkError::Http { status: 404, .. })
    ));
    assert!(dir.join("boards-0-old.bin").exists());
}

#[test]
fn a_name_that_would_leave_the_folder_is_refused() {
    let files = ExplorerFiles {
        boards: vec!["../../evil.bin".into()],
        comps: "comps-1.bin".into(),
    };
    let client = Client::new(&closed_port_url()).unwrap();
    let store = BoardStore::new(temp_dir("boards-names"), rules());
    assert!(matches!(
        store.sync(&client, &files),
        Err(LinkError::Decode(_))
    ));
}
