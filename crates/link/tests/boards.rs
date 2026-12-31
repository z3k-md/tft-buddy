//! The ranked boards end to end: the server's own board files, read from a fake server and from disk,
//! hold what the server says they do (its `contract/boards.ts` wrote both), and Explorer answers
//! from them.

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use buddy_link::*;
use buddy_set::Catalog;
use common::*;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Expected {
    explorer: ExplorerFiles,
    samples: Vec<Sampled>,
    selections: Vec<Selection>,
}

/// What the server's own Explorer answers for `terms`, `unit:<id>` and `item:<id>`.
#[derive(Deserialize)]
struct Selection {
    terms: Vec<String>,
    answer: Value,
}

/// How many boards the server counts in a sample, and how they placed.
#[derive(Deserialize)]
struct Sampled {
    #[serde(flatten)]
    sample: Sample,
    games: usize,
    avg: f64,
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

/// The server's boards.
static BOARDS: LazyLock<Boards> = LazyLock::new(|| {
    let store = served(catalog("Completed"));
    store
        .load(&expected().explorer, &Sample::default())
        .unwrap()
});

/// The server's files, only to load: a sync deletes the ones it doesn't list.
fn served(catalog: Arc<Catalog>) -> BoardStore {
    BoardStore::new(fixture_path("contract/boards"), catalog)
}

/// `unit:<id>`, `item:<id>` and `part:<id>`, a component.
fn typed(terms: &[&str]) -> Vec<Term> {
    let term = |term: &&str| {
        let (kind, id) = term.split_once(':').unwrap();
        let id = id.to_owned();
        match kind {
            "unit" => Term::Unit {
                id,
                star: 1,
                exact: false,
            },
            "item" => Term::Item { id, on: None },
            _ => Term::Component { id },
        }
    };
    terms.iter().map(term).collect()
}

fn explore(boards: &Boards, terms: &[Term]) -> Explored {
    boards.explore(terms, Levels::default()).unwrap()
}

/// What the server's boards are made of, with "Sword" an item of this kind.
fn catalog(sword: &str) -> Arc<Catalog> {
    let unit = |id| json!({ "id": id, "name": id, "base_name": id, "cost": 4, "traits": ["Jazz"] });
    let item = |id, category, parts: [&str; 2]| json!({ "id": id, "name": id, "category": category, "components": parts });
    let units = ["A1", "B1", "C1"].map(unit);
    let pack = json!({
        "set": 19,
        "version": "",
        "generated_ms": 0,
        "units": units,
        "traits": [{ "id": "Jazz", "name": "Jazz", "breakpoints": [1, 2] }],
        "items": [
            item("Sword", sword, ["Iron", "Wood"]),
            item("Bow", "Completed", ["Wood", "Silk"]),
            item("Rod", "Completed", ["Silk", "Iron"]),
            { "id": "Jazz_Emblem", "name": "Jazz Emblem", "category": "Emblem", "trait": "Jazz" },
        ],
    });
    Catalog::from_setpack(&serde_json::from_value(pack).unwrap()).into()
}

#[test]
fn the_boards_hold_what_the_server_says() {
    let boards = &*BOARDS;
    assert!(boards.len() > 1000);
    for Selection { terms, answer } in expected().selections {
        let terms: Vec<&str> = terms.iter().map(String::as_str).collect();
        let ours = explore(boards, &typed(&terms));
        assert_eq!(ours.boards, answer["overall"]["games"], "{terms:?}");
        let theirs = answer["comps"].as_array().unwrap().iter();
        let theirs: BTreeMap<&str, u64> = theirs
            .map(|c| (c["key"].as_str().unwrap(), c["games"].as_u64().unwrap()))
            .collect();
        for comp in ours.comps.iter().filter(|g| g.without.is_empty()) {
            assert!(!comp.rows.is_empty(), "{terms:?}");
            for row in &comp.rows {
                let all = theirs[row.key.as_str()];
                assert!(u64::from(row.boards) <= all, "{terms:?}: {}", row.key);
            }
        }
    }
}

#[test]
fn each_sample_holds_the_boards_the_server_counts() {
    let store = served(catalog("Completed"));
    let Expected {
        explorer: files,
        samples,
        ..
    } = expected();
    assert!(samples.len() > 2);
    for Sampled { sample, games, avg } in samples {
        let boards = store.load(&files, &sample).unwrap();
        assert_eq!(boards.len(), games, "{sample:?}");
        assert!(games > 0 && games < BOARDS.len(), "{sample:?}");
        let average = explore(&boards, &[]).average.unwrap();
        // Explorer gives it to two places.
        assert!((average - avg).abs() <= 0.005, "{sample:?}: {average}");
        // Each kept board still has its own champions.
        let with = |boards: &Boards| explore(boards, &typed(&["unit:A1"])).boards;
        assert!(with(&boards) > 0 && with(&boards) < with(&BOARDS));
    }
}

#[test]
fn a_ranks_boards_come_with_every_ranks_for_artifacts() {
    let (store, files) = (served(catalog("Artifact")), expected().explorer);
    let of = |rank, regions: &[Region]| {
        let regions = regions.to_vec();
        let sample = Sample {
            rank,
            regions,
            ..Sample::default()
        };
        let boards = store.load(&files, &sample).unwrap();
        explore(&boards, &typed(&["item:Sword"]))
    };
    for regions in [&Region::ALL[..], &[Region::Na, Region::Kr]] {
        let (some, all) = (of(Rank::Master, regions), of(Rank::Emerald, regions));
        assert!(some.boards < all.boards);
        assert!(!all.held.is_empty());
        assert_eq!(some.held, all.held);
    }
}

#[test]
fn the_samples_file_is_fetched_only_for_part_of_the_sample() {
    let files = expected().explorer;
    let dir = temp_dir("boards-samples-sync");
    let store = BoardStore::new(&dir, catalog("Completed"));
    let masters = Sample {
        rank: Rank::Master,
        ..Sample::default()
    };
    let whole: Vec<_> = files.boards.iter().chain([&files.comps]).collect();
    let samples = files.samples.as_ref().unwrap();
    let replies = whole.iter().copied().chain([samples]).map(|n| reply(n));
    let fake = Fake::start(replies.collect());
    let all = store
        .sync(&fake.client(), &files, &Sample::default())
        .unwrap();
    for name in &whole {
        assert_eq!(fake.next().target, format!("/api/boards/{name}"));
    }
    let some = store.sync(&fake.client(), &files, &masters).unwrap();
    assert_eq!(fake.next().target, format!("/api/boards/{samples}"));
    assert!(some.len() < all.len());
    // Going back keeps it, for the next time.
    store
        .sync(&fake.client(), &files, &Sample::default())
        .unwrap();
    assert!(dir.join(samples).exists());

    let older = ExplorerFiles {
        samples: None,
        ..files
    };
    assert!(store.load(&older, &masters).is_none());
    assert!(store.load(&older, &Sample::default()).is_some());
}

/// What Explorer answers for a few selections, kept in `explorer.json` for the UI's
/// tests and its browser mock. `BLESS=1 cargo test -p buddy-link --test boards` rewrites it after a
/// deliberate change.
#[test]
fn the_explorer_fixture_is_what_explorer_answers() {
    let boards = &*BOARDS;
    let cases: [&[&str]; 5] = [
        &[],
        &["part:Wood", "part:Silk", "part:Iron"],
        &["unit:A1", "item:Jazz_Emblem"],
        &["unit:A1", "unit:B1", "item:Sword"],
        &["item:Sword"],
    ];
    let mut cases = cases.map(typed).to_vec();
    let (id, count) = ("Jazz".into(), 1);
    cases.push(vec![Term::Trait { id, count }]);
    let now: Vec<_> = cases.iter().map(|c| explore(boards, c)).collect();
    assert!(!now[1].slams.is_empty() && !now[3].comps[0].without.is_empty());
    assert!(!now[5].depths.is_empty() && !now[5].carries.is_empty());
    assert!(!now[4].held.is_empty());
    kept("explorer.json", &now);
}

/// Explorer's table for a few filters, kept in `tables.json` as `explorer.json` is.
#[test]
fn the_table_fixture_is_what_the_boards_answer() {
    let filter = |terms: &[&str], without| Filter {
        any: typed(terms)
            .into_iter()
            .map(|term| Part { term, without })
            .map(|part| Choice { all: vec![part] })
            .collect(),
    };
    let cases = [
        vec![],
        vec![filter(&["unit:A1"], false), filter(&["item:Sword"], true)],
        vec![filter(&["item:Sword"], false)],
    ];
    let table = |filters: &Vec<Filter>| BOARDS.table(filters, Levels::default()).unwrap();
    let tables: Vec<Table> = cases.iter().map(table).collect();
    assert_eq!(tables[0].total.boards as usize, BOARDS.len());
    assert!(!tables[1].held[0].rows.is_empty() && !tables[1].comps.is_empty());
    assert!(tables[1].items.iter().all(|row| row.id != "Sword"));
    assert!(tables[1].holders.is_empty() && !tables[2].holders.is_empty());
    kept("tables.json", &tables);
}

/// The boards broken down, one with an emblem, and the emblem split, kept in `breakdowns.json` and
/// `emblem_split.json` as `explorer.json` is.
#[test]
fn the_breakdown_fixtures_are_what_the_boards_answer() {
    let boards = &*BOARDS;
    let comp = &explore(boards, &[]).comps[0].rows[0];
    let carriers = comp.carriers.iter().map(|c| &c.unit_id);
    let lineup: Vec<String> = carriers.chain(&comp.unit_ids).cloned().collect();
    let of = |bonus: &[String]| boards.breakdown(&lineup, bonus).unwrap();
    let (plain, worn) = (of(&[]), of(&["Jazz".into()]));
    assert!(!plain.emblems.is_empty() && !plain.components.is_empty());
    kept("breakdowns.json", &vec![plain, worn]);
    kept("emblem_split.json", &boards.emblem_split());
}

/// What a champion changes on a board, kept in `board_fits.json` as `explorer.json` is.
#[test]
fn the_fit_fixture_is_what_the_boards_answer() {
    let team = ["A1", "A2", "Flex1"].map(String::from);
    let fit = |unit| BOARDS.fit(&team, unit, Levels::default());
    let fits = vec![fit("Flex2"), fit("A1")];
    assert!(fits[0].joins.is_some() && !fits[0].replaces.is_empty());
    kept("board_fits.json", &fits);
}

#[test]
fn a_sync_fetches_only_new_files_and_drops_old_ones() {
    let files = expected().explorer;
    let dir = temp_dir("boards-sync");
    let store = BoardStore::new(&dir, catalog("Completed"));
    assert!(store.load(&files, &Sample::default()).is_none());
    // Two files are here already, one of them no longer listed.
    std::fs::write(dir.join(&files.boards[0]), bytes(&files.boards[0])).unwrap();
    std::fs::write(dir.join("boards-0-old.bin"), b"old").unwrap();

    let missing: Vec<_> = files.boards[1..].iter().chain([&files.comps]).collect();
    let fake = Fake::start(missing.iter().map(|name| reply(name)).collect());
    let boards = store
        .sync(&fake.client(), &files, &Sample::default())
        .unwrap();
    assert_eq!(boards.len(), BOARDS.len());
    for name in &missing {
        assert_eq!(fake.next().target, format!("/api/boards/{name}"));
    }
    assert!(!dir.join("boards-0-old.bin").exists());
    // Now offline.
    assert_eq!(
        store.load(&files, &Sample::default()).unwrap().len(),
        boards.len()
    );
}

#[test]
fn a_dropped_connection_is_tried_once_more() {
    let files = expected().explorer;
    let names: Vec<_> = files.boards.iter().chain([&files.comps]).collect();
    let mut replies = vec![Reply::Dropped];
    replies.extend(names.iter().map(|name| reply(name)));
    let store = BoardStore::new(temp_dir("boards-dropped"), catalog("Completed"));
    let boards = store
        .sync(&Fake::start(replies).client(), &files, &Sample::default())
        .unwrap();
    assert_eq!(boards.len(), BOARDS.len());

    let dropped = Fake::start(vec![Reply::Dropped, Reply::Dropped]);
    let store = BoardStore::new(temp_dir("boards-dropped-twice"), catalog("Completed"));
    assert!(matches!(
        store.sync(&dropped.client(), &files, &Sample::default()),
        Err(LinkError::Unreachable { .. })
    ));
}

#[test]
fn a_copy_damaged_on_disk_is_fetched_again_in_the_same_sync() {
    let files = expected().explorer;
    let dir = temp_dir("boards-damaged-copy");
    let store = BoardStore::new(&dir, catalog("Completed"));
    for name in files.names() {
        std::fs::write(dir.join(name), bytes(name)).unwrap();
    }
    let mut points_past = bytes(&files.boards[1]);
    *points_past.last_mut().unwrap() = 254;
    std::fs::write(dir.join(&files.boards[1]), points_past).unwrap();
    std::fs::write(dir.join(&files.comps), b"").unwrap();
    assert!(store.load(&files, &Sample::default()).is_none());

    let fake = Fake::start(vec![reply(&files.boards[1]), reply(&files.comps)]);
    let boards = store
        .sync(&fake.client(), &files, &Sample::default())
        .unwrap();
    assert_eq!(explore(&boards, &[]), explore(&BOARDS, &[]));
    assert!(store.load(&files, &Sample::default()).is_some());
}

#[test]
fn a_failed_or_damaged_download_keeps_what_was_there() {
    let files = expected().explorer;
    let dir = temp_dir("boards-damaged");
    let store = BoardStore::new(&dir, catalog("Completed"));
    std::fs::write(dir.join("boards-0-old.bin"), b"old").unwrap();
    let cut = bytes(&files.boards[1]);
    let fake = Fake::start(vec![
        reply(&files.boards[0]),
        file_reply(&cut[..cut.len() / 2]),
        json_reply("404 Not Found", r#"{"error":"No such board file."}"#),
    ]);
    let client = fake.client();
    assert!(matches!(
        store.sync(&client, &files, &Sample::default()),
        Err(LinkError::Decode(_))
    ));
    assert!(!dir.join(&files.boards[1]).exists());
    // The good one was kept, so the next try starts at the bad one.
    assert!(matches!(
        store.sync(&client, &files, &Sample::default()),
        Err(LinkError::Http { status: 404, .. })
    ));
    assert!(dir.join("boards-0-old.bin").exists());
}

#[test]
fn a_name_that_would_leave_the_folder_is_refused() {
    let files = ExplorerFiles {
        boards: vec!["../../evil.bin".into()],
        comps: "comps-1.bin".into(),
        samples: None,
    };
    let client = Client::new(&closed_port_url()).unwrap();
    let store = BoardStore::new(temp_dir("boards-names"), catalog("Completed"));
    assert!(matches!(
        store.sync(&client, &files, &Sample::default()),
        Err(LinkError::Decode(_))
    ));
}
