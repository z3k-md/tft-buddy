//! The ranked boards end to end: the server's own board files, read from a fake server and from disk,
//! hold what the server says they do (its `contract/boards.ts` wrote both), and Explorer answers
//! from them.

mod common;

use std::time::Duration;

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

fn fixture_boards() -> Boards {
    BoardStore::new(fixture_path("contract/boards"))
        .load(&expected().explorer)
        .unwrap()
}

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

fn recipes() -> Vec<Recipe> {
    let parts = ["Iron", "Wood", "Silk"];
    ["Sword", "Bow", "Rod"]
        .iter()
        .enumerate()
        .map(|(at, item)| Recipe {
            item: (*item).into(),
            components: [parts[at].into(), parts[(at + 1) % 3].into()],
            completed: true,
        })
        .collect()
}

#[test]
fn the_boards_hold_what_the_server_says() {
    let boards = fixture_boards();
    assert!(boards.len() > 1000);
    for Selection { terms, answer } in expected().selections {
        let terms: Vec<&str> = terms.iter().map(String::as_str).collect();
        let ours = boards.explore(&holding(&terms), &recipes()).unwrap();
        assert_eq!(ours.boards, answer["overall"]["games"], "{terms:?}");
        for comp in &ours.comps {
            let theirs = answer["comps"].as_array().unwrap();
            let theirs = theirs.iter().find(|c| c["key"] == comp.key).unwrap();
            assert_eq!(comp.games, theirs["games"], "{terms:?} in {}", comp.key);
        }
    }
}

#[test]
fn a_selection_holds_at_most_twelve_things_and_eight_components() {
    let boards = fixture_boards();
    let ask = |terms: Vec<&str>| boards.explore(&holding(&terms), &recipes());
    let refused = |e| matches!(e, Err(LinkError::InvalidSelection));
    assert!(ask(vec!["unit:A1"; 12]).is_ok());
    assert!(refused(ask(vec!["unit:A1"; 13])));
    assert!(ask(vec!["part:Iron"; 8]).is_ok());
    assert!(refused(ask(vec!["part:Iron"; 9])));
    assert_eq!(
        LinkError::InvalidSelection.to_string(),
        "Explorer takes at most 12 picks, 8 of them components."
    );
}

/// What Explorer answers for a few selections, kept in `explorer.json` so types.check.ts holds the
/// UI to its shape. `BLESS=1 cargo test -p buddy-link --test boards` rewrites it after a
/// deliberate change.
#[test]
fn the_explorer_fixture_is_what_explorer_answers() {
    let boards = fixture_boards();
    let cases: [&[&str]; 4] = [
        &[],
        &["item:Sword", "part:Wood", "part:Silk", "part:Iron"],
        &["unit:A1", "item:Jazz_Emblem"],
        &["unit:A1", "unit:B1", "item:Sword"],
    ];
    let now: Vec<_> = cases
        .iter()
        .map(|terms| boards.explore(&holding(terms), &recipes()).unwrap())
        .collect();
    assert!(!now[1].comps[0].crafted.is_empty() && !now[3].drops.is_empty());
    kept("explorer.json", &now);
}

/// Holds a fixture to `now`, or writes it with `BLESS=1`.
fn kept(name: &str, now: &impl serde::Serialize) {
    let now = serde_json::to_string_pretty(now).unwrap() + "\n";
    let path = fixture_path(name);
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&path, &now).unwrap();
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        kept.replace("\r\n", "\n") == now,
        "{name} is out of date: rerun with BLESS=1"
    );
}

/// A comp opened up and picked from, and the emblem split, kept in `comp_views.json` and
/// `emblem_split.json` as `explorer.json` is.
#[test]
fn the_comp_fixtures_are_what_the_boards_answer() {
    let boards = fixture_boards();
    let emblems = ["Jazz_Emblem".to_owned()];
    let comp = &boards.explore(&holding(&[]), &recipes()).unwrap().comps[0];
    let open = |emblem: Option<&str>, adds: Vec<String>| {
        let ask = CompAsk {
            key: comp.key.clone(),
            lineup: comp.lineup.as_ref().unwrap().unit_ids.clone(),
            emblem: emblem.map(String::from),
            adds,
            ..CompAsk::default()
        };
        boards.open_comp(&ask, &recipes(), &emblems).unwrap()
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
    kept("emblem_split.json", &boards.emblem_split(&emblems));
}

#[test]
fn a_sync_fetches_only_new_files_and_drops_old_ones() {
    let files = expected().explorer;
    let dir = temp_dir("boards-sync");
    let store = BoardStore::new(&dir);
    assert!(store.load(&files).is_none());
    // Two files are here already, one of them no longer listed.
    std::fs::write(dir.join(&files.boards[0]), bytes(&files.boards[0])).unwrap();
    std::fs::write(dir.join("boards-0-old.bin"), b"old").unwrap();

    let missing: Vec<_> = files.boards[1..].iter().chain([&files.comps]).collect();
    let fake = Fake::start(missing.iter().map(|name| reply(name)).collect());
    let boards = store.sync(&fake.client(), &files).unwrap();
    assert_eq!(boards.len(), fixture_boards().len());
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
    let mut replies = vec![Reply::Hang(Duration::ZERO)];
    replies.extend(names.iter().map(|name| reply(name)));
    let store = BoardStore::new(temp_dir("boards-dropped"));
    let boards = store.sync(&Fake::start(replies).client(), &files).unwrap();
    assert_eq!(boards.len(), fixture_boards().len());

    let dropped = Fake::start(vec![
        Reply::Hang(Duration::ZERO),
        Reply::Hang(Duration::ZERO),
    ]);
    let store = BoardStore::new(temp_dir("boards-dropped-twice"));
    assert!(matches!(
        store.sync(&dropped.client(), &files),
        Err(LinkError::Unreachable { .. })
    ));
}

#[test]
fn a_failed_or_damaged_download_keeps_what_was_there() {
    let files = expected().explorer;
    let dir = temp_dir("boards-damaged");
    let store = BoardStore::new(&dir);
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
    let client = Client::new(ClientConfig::new(closed_port_url())).unwrap();
    let store = BoardStore::new(temp_dir("boards-names"));
    assert!(matches!(
        store.sync(&client, &files),
        Err(LinkError::Decode(_))
    ));
}
