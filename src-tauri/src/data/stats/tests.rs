use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;

use buddy_link::{LateBoards, Rank, RankedBy, StatsCollab};

use super::commands::on_boards;
use super::*;
use crate::data::testing::{self, TempDir};

const SET: u32 = 19;

fn pack(set: u32, patch: &str) -> StatsPack {
    StatsPack {
        schema: 1,
        set,
        patch: patch.into(),
        platform: "na1".into(),
        lobby_floor_score: 0,
        rank: None,
        rank_by: RankedBy::default(),
        average: None,
        patch_start_ms: 0,
        newest_game_ms: 0,
        generated_ms: 0,
        sampled_boards: 0,
        comps: vec![],
        items: vec![],
        builds: BTreeMap::new(),
        emblems: vec![],
        collab: Some(vec![]),
        finishes: Some(vec![]),
        explorer: None,
    }
}

/// A catalog server that sends the pack `answer` gives, or an error for `None`.
fn server(answer: impl Fn() -> Option<StatsPack> + Send + 'static) -> ServerSettings {
    serve(move |_| answer().map(|pack| serde_json::to_vec(&pack).unwrap()))
}

/// A catalog server that sends what `answer` gives for the path asked, or an error for `None`.
fn serve(answer: impl Fn(&str) -> Option<Vec<u8>> + Send + 'static) -> ServerSettings {
    let server_url = testing::serve(move |request| {
        // "GET /api/pack HTTP/1.1"
        let path = request[0].split(' ').nth(1).unwrap();
        match answer(path) {
            Some(body) => testing::answer("200 OK", "", &body),
            None => testing::answer("500 Internal Server Error", "", b""),
        }
    });
    ServerSettings {
        server_url,
        ..ServerSettings::default()
    }
}

/// A server that says when it's asked, and answers with `pack` once told to.
fn held(pack: StatsPack) -> (ServerSettings, Receiver<()>, Sender<()>) {
    let (asked, asks) = mpsc::channel();
    let (go, wait) = mpsc::channel::<()>();
    let settings = server(move || {
        let _ = asked.send(());
        let _ = wait.recv();
        Some(pack.clone())
    });
    (settings, asks, go)
}

/// An empty cache folder, or one holding `cached`, sent by the server it's paired with.
fn cache_dir(name: &str, cached: Option<(&ServerSettings, StatsPack)>) -> TempDir {
    let dir = TempDir::new(&format!("stats-{name}"));
    if let Some((from, pack)) = cached {
        let cached = Cached {
            server: Some(from.server_url.clone()),
            route: None,
            etag: None,
            fetched_ms: 5,
            pack,
        };
        Cache::new(&dir).store(&cached).unwrap();
    }
    dir
}

/// The stats started, and a word each time they change: the first is already taken.
fn start(dir: &Path, settings: &ServerSettings) -> (Arc<Stats>, Receiver<()>) {
    let (tx, changes) = mpsc::channel();
    let on_change = move || {
        let _ = tx.send(());
    };
    let mut catalog = Catalog::bundled();
    catalog.set = SET;
    let stats = Stats::start(on_change, dir, catalog.into(), settings);
    next(&changes);
    (stats, changes)
}

fn next(signals: &Receiver<()>) {
    signals.recv_timeout(Duration::from_secs(10)).unwrap();
}

/// A pack of this patch that names its own files of ranked boards.
fn pack_with_boards(patch: &str) -> StatsPack {
    StatsPack {
        explorer: Some(ExplorerFiles {
            boards: vec![format!("boards-{patch}.bin")],
            comps: format!("comps-{patch}.bin"),
            samples: Some(format!("samples-{patch}.bin")),
        }),
        ..pack(SET, patch)
    }
}

/// A file of ranked boards, or of their comps: `boards` boards with no units, on no known comp.
fn board_file(path: &str, boards: usize) -> Vec<u8> {
    let (header, columns) = if path.contains("samples") {
        // One Master, in Korea; the rest are Emerald, in NA.
        let header = format!(
            r#"{{"ranks":["emerald","diamond","master"],"regions":["na","kr"],"boards":{boards}}}"#
        );
        let mut players = vec![0; boards];
        players[0] = 2 | 1 << 4;
        (header, players)
    } else if path.contains("comps") {
        (
            format!(r#"{{"comps":[],"boards":{boards}}}"#),
            vec![255; boards],
        )
    } else {
        let header = format!(r#"{{"units":[],"items":[],"boards":{boards},"copies":0,"held":0}}"#);
        (header, vec![0; 2 * boards])
    };
    file(&header, &columns)
}

fn file(header: &str, columns: &[u8]) -> Vec<u8> {
    let length = (header.len() as u32).to_le_bytes();
    [b"TFTB", &length[..], header.as_bytes(), columns].concat()
}

/// How many ranked boards a question is asked of, or what the player is told.
fn asked_of(stats: &Stats) -> Result<usize, String> {
    tauri::async_runtime::block_on(on_boards(stats, "test", Boards::len))
}

fn boards_status(stats: &Stats) -> StatsStatus {
    stats.overview().pack.unwrap().explorer_status
}

/// The name the UI knows the boards in use by.
fn boards_named(stats: &Stats) -> Option<String> {
    stats.overview().pack?.explorer_boards
}

/// The status, and the patch of the pack shown.
fn shown(stats: &Stats) -> (StatsStatus, Option<String>) {
    let overview = stats.overview();
    (overview.status, overview.pack.map(|p| p.patch))
}

#[test]
fn a_cached_pack_shows_at_once_but_only_for_the_server_it_came_from() {
    let (ours, _asks, _go) = held(pack(SET, "new"));
    let (other, _other_asks, _other_go) = held(pack(SET, "new"));
    let dir = cache_dir("cached", Some((&ours, pack(SET, "cached"))));
    let (stats, _changes) = start(&dir, &ours);
    assert_eq!(shown(&stats), (StatsStatus::Loading, Some("cached".into())));
    let (stats, _changes) = start(&dir, &other);
    assert_eq!(shown(&stats), (StatsStatus::Loading, None));
}

#[test]
fn a_collab_group_is_found_by_its_champions() {
    let ids = |names: [&str; 2]| names.map(String::from).to_vec();
    let late = LateBoards {
        collab: [10; 8],
        others: [10; 8],
    };
    let group = StatsCollab {
        unit_ids: ids(["Gnar", "Mel"]),
        late,
    };
    let ours = server(move || {
        Some(StatsPack {
            collab: Some(vec![group.clone()]),
            ..pack(SET, "new")
        })
    });
    let dir = cache_dir("collab", None);
    let (stats, changes) = start(&dir, &ours);
    assert_eq!(stats.late_collab(&ids(["Gnar", "Mel"])), None);
    while stats.overview().status != StatsStatus::Ready {
        next(&changes);
    }
    assert!(stats.late_collab(&ids(["Gnar", "Mel"])).is_some());
    assert_eq!(stats.late_collab(&ids(["Gnar", "Sona"])), None);
}

#[test]
fn a_teams_holders_are_the_ones_with_a_full_build() {
    let team = ["Vi", "Jinx", "Ashe", "Gnar", "Mel", "Sona"].map(String::from);
    let boards = 30;
    let header = serde_json::json!({
        "units": team,
        "items": ["DA_GuinsoosRageblade", "DA_InfinityEdge", "DA_LastWhisper", "DA_ThiefsGloves"],
        "boards": boards, "copies": 6 * boards, "held": 4 * boards,
    });
    // Fourth at level 8, all at one star: Vi with a build, Jinx with Thief's Gloves, the rest bare.
    let columns = [
        vec![3 | 8 << 3; boards],
        vec![6; boards],
        [0, 1, 2, 3, 4, 5].repeat(boards),
        [1 | 3 << 4, 1 | 1 << 4, 1, 1, 1, 1].repeat(boards),
        [0, 1, 2, 3].repeat(boards),
    ];
    let file = file(&header.to_string(), &columns.concat());
    let settings = serve(move |path| match path {
        "/api/pack" => Some(serde_json::to_vec(&pack_with_boards("1")).unwrap()),
        _ if path.contains("/boards-") => Some(file.clone()),
        _ => Some(board_file(path, boards)),
    });
    let dir = cache_dir("holders", None);
    let (stats, changes) = start(&dir, &settings);
    assert_eq!(stats.holders(&team, &[]), [""; 0]);
    while asked_of(&stats) != Ok(boards) {
        next(&changes);
    }
    assert_eq!(stats.holders(&team, &[]), ["Vi"]);
}

#[test]
fn an_answer_from_the_server_before_is_dropped() {
    let (old, old_asks, old_go) = held(pack(SET, "old"));
    let (new, new_asks, new_go) = held(pack(SET, "new"));
    let dir = cache_dir("generation", None);
    let (stats, changes) = start(&dir, &old);
    next(&old_asks);
    // Another server is named while the first is still answering.
    stats.settings_changed(&old, &new);
    next(&changes);
    old_go.send(()).unwrap();
    // The new one is asked only once the old one's answer is dealt with.
    next(&new_asks);
    assert_eq!(shown(&stats), (StatsStatus::Loading, None));
    new_go.send(()).unwrap();
    next(&changes);
    assert_eq!(shown(&stats), (StatsStatus::Ready, Some("new".into())));
}

#[test]
fn a_pack_for_another_set_is_never_shown() {
    let next_set = server(|| Some(pack(SET + 1, "new")));
    let dir = cache_dir("other-set", Some((&next_set, pack(SET, "cached"))));
    let (stats, changes) = start(&dir, &next_set);
    next(&changes);
    assert_eq!(
        shown(&stats),
        (StatsStatus::OtherSet { set: SET + 1 }, None)
    );
    // Nor from the cache at the next start.
    let (stats, _changes) = start(&dir, &next_set);
    assert_eq!(shown(&stats).1, None);
}

#[test]
fn without_ranked_boards_the_player_is_told_why() {
    let none = server(|| Some(pack(SET, "new")));
    let dir = cache_dir("no-boards", None);
    let (stats, changes) = start(&dir, &none);
    next(&changes);
    assert_eq!(
        asked_of(&stats),
        Err("This catalog server has no ranked boards.".into())
    );
    stats.settings_changed(
        &none,
        &ServerSettings {
            server_url: "off".into(),
            ..ServerSettings::default()
        },
    );
    assert_eq!(
        asked_of(&stats),
        Err("This needs a catalog server with stats for this set.".into())
    );
}

#[test]
fn ranked_boards_answer_once_theyre_here_and_until_newer_ones_are() {
    let (go, wait) = mpsc::channel::<()>();
    let packs = Cell::new(0);
    let settings = serve(move |path| {
        if path == "/api/pack" {
            packs.set(packs.get() + 1);
            let pack = pack_with_boards(&packs.get().to_string());
            return Some(serde_json::to_vec(&pack).unwrap());
        }
        if path.contains("/boards-") {
            let _ = wait.recv();
        }
        Some(board_file(
            path,
            if path.contains("-1.bin") { 3 } else { 5 },
        ))
    });
    let dir = cache_dir("boards", None);
    let (stats, changes) = start(&dir, &settings);
    next(&changes);
    assert_eq!(shown(&stats).1.as_deref(), Some("1"));
    let waiting = Err("The ranked boards are still downloading.".into());
    assert_eq!((asked_of(&stats), boards_named(&stats)), (waiting, None));
    go.send(()).unwrap();
    next(&changes);
    let first = (Ok(3), Some("comps-1.bin".into()));
    assert_eq!((asked_of(&stats), boards_named(&stats)), first);

    // The next pack names newer ones: the old ones answer while they download.
    stats.wake.send(()).unwrap();
    next(&changes);
    assert_eq!(shown(&stats).1.as_deref(), Some("2"));
    assert_eq!((asked_of(&stats), boards_named(&stats)), first);
    assert_eq!(boards_status(&stats), StatsStatus::Loading);
    go.send(()).unwrap();
    next(&changes);
    let newer = (Ok(5), Some("comps-2.bin".into()));
    assert_eq!((asked_of(&stats), boards_named(&stats)), newer);
}

/// The keys of the comps shown, and of those each emblem is good in.
fn comp_keys(stats: &Stats) -> Vec<String> {
    let pack = stats.overview().pack.unwrap();
    let emblems = pack.emblems.into_iter().flat_map(|e| e.comps);
    let comps = pack.comps.into_iter().map(|c| c.key);
    comps.chain(emblems.map(|c| c.key)).collect()
}

#[test]
fn the_comps_shown_are_those_of_the_boards_that_answer() {
    let packs = Cell::new(0);
    let (go, wait) = mpsc::channel::<bool>();
    let settings = serve(move |path| {
        if path != "/api/pack" {
            return wait.recv().unwrap_or(true).then(|| board_file(path, 3));
        }
        packs.set(packs.get() + 1);
        let n = packs.get().to_string();
        let mut pack = pack_with_boards(&n);
        if n == "3" {
            pack.explorer = None;
        }
        let mut pack = serde_json::to_value(&pack).unwrap();
        pack["comps"] = serde_json::json!([{
            "key": n, "name": "", "core": [], "carries": [], "trait_ids": [], "count": 1,
            "avg_place": 4.0, "top4_rate": 0.5, "win_rate": 0.1, "play_rate": 0.1, "lineups": [],
        }]);
        pack["emblems"] = serde_json::json!([{
            "item_id": "", "count": 1, "avg_place": 4.0, "delta": null, "holders": [],
            "comps": [{ "key": n, "count": 1, "delta": 0.0 }],
        }]);
        Some(serde_json::to_vec(&pack).unwrap())
    });
    let dir = cache_dir("comps", None);
    let (stats, changes) = start(&dir, &settings);
    next(&changes);
    assert_eq!(
        comp_keys(&stats),
        ["1", "1"],
        "a pack shows before its boards"
    );
    (0..2).for_each(|_| go.send(true).unwrap());
    next(&changes);
    assert_eq!(asked_of(&stats), Ok(3));

    // The next's boards are on their way, then fail: the comps stay with the boards they name.
    stats.wake.send(()).unwrap();
    next(&changes);
    assert_eq!(shown(&stats).1.as_deref(), Some("2"));
    assert_eq!(
        (comp_keys(&stats), asked_of(&stats)),
        (vec!["1".into(); 2], Ok(3))
    );
    go.send(false).unwrap();
    next(&changes);
    assert!(matches!(boards_status(&stats), StatsStatus::Error { .. }));
    assert_eq!(comp_keys(&stats), ["1", "1"]);

    // And one that names no boards has none.
    stats.wake.send(()).unwrap();
    next(&changes);
    assert_eq!(comp_keys(&stats), ["3", "3"]);
    assert!(asked_of(&stats).is_err());
}

#[test]
fn a_pack_for_another_set_takes_the_ranked_boards_before_it_away() {
    let packs = Cell::new(0);
    let settings = serve(move |path| {
        if path != "/api/pack" {
            return Some(board_file(path, 3));
        }
        let set = SET + packs.replace(packs.get() + 1).min(1);
        let pack = StatsPack {
            set,
            ..pack_with_boards("1")
        };
        Some(serde_json::to_vec(&pack).unwrap())
    });
    let dir = cache_dir("boards-other-set", None);
    let (stats, changes) = start(&dir, &settings);
    while asked_of(&stats) != Ok(3) {
        next(&changes);
    }
    stats.wake.send(()).unwrap();
    next(&changes);
    assert_eq!(shown(&stats).0, StatsStatus::OtherSet { set: SET + 1 });
    assert_eq!(
        asked_of(&stats),
        Err("This needs a catalog server with stats for this set.".into())
    );
}

#[test]
fn another_rank_gets_its_own_pack_and_only_its_boards() {
    let whole = serve(|path| {
        let patch = match path {
            "/api/pack" => "whole",
            "/api/packs/master-na-euw-kr" => "masters",
            _ if path.starts_with("/api/packs/") => return None,
            _ => return Some(board_file(path, 3)),
        };
        let pack = StatsPack {
            patch: patch.into(),
            ..pack_with_boards("1")
        };
        Some(serde_json::to_vec(&pack).unwrap())
    });
    let masters = ServerSettings {
        sample: Sample {
            rank: Rank::Master,
            ..Sample::default()
        },
        ..whole.clone()
    };
    let dir = cache_dir("sample", None);
    let (stats, changes) = start(&dir, &whole);
    let wait_for = |boards: usize| {
        while asked_of(&stats) != Ok(boards) {
            next(&changes);
        }
    };
    wait_for(3);
    assert_eq!(shown(&stats).1.as_deref(), Some("whole"));
    assert_eq!(boards_named(&stats), Some("comps-1.bin".into()));

    stats.settings_changed(&whole, &masters);
    // The other sample's numbers never pass for this one's.
    assert_ne!(shown(&stats).1.as_deref(), Some("whole"));
    wait_for(1);
    assert_eq!(shown(&stats).1.as_deref(), Some("masters"));
    let named = Some("comps-1.bin master-na-euw-kr".into());
    assert_eq!(boards_named(&stats), named);
    // Kept for the next start, which shows it at once.
    let (again, _changes) = start(&dir, &masters);
    assert_eq!(shown(&again).1.as_deref(), Some("masters"));
}

#[test]
fn ranked_boards_that_cant_be_fetched_say_so_until_they_are() {
    let up = Arc::new(AtomicBool::new(false));
    let is_up = up.clone();
    let settings = serve(move |path| match path {
        "/api/pack" => Some(serde_json::to_vec(&pack_with_boards("1")).unwrap()),
        _ => is_up.load(Ordering::SeqCst).then(|| board_file(path, 3)),
    });
    let dir = cache_dir("boards-failed", None);
    let (stats, changes) = start(&dir, &settings);
    next(&changes);
    assert_eq!(boards_status(&stats), StatsStatus::Loading);
    // The panel is told of the failure without asking.
    next(&changes);
    let told = asked_of(&stats).unwrap_err();
    let message = told.clone();
    assert_eq!(boards_status(&stats), StatsStatus::Error { message });
    assert!(
        told.starts_with("Couldn't download the ranked boards: "),
        "{told}"
    );
    up.store(true, Ordering::SeqCst);
    stats.wake.send(()).unwrap();
    while asked_of(&stats).is_err() {
        next(&changes);
    }
    assert_eq!(asked_of(&stats), Ok(3));
    assert_eq!(boards_status(&stats), StatsStatus::Ready);
}

#[test]
fn newer_boards_arent_called_failed_for_those_before_them() {
    let (go, wait) = mpsc::channel::<()>();
    let packs = Cell::new(0);
    let settings = serve(move |path| {
        if path == "/api/pack" {
            packs.set(packs.get() + 1);
            let pack = pack_with_boards(&packs.get().to_string());
            return Some(serde_json::to_vec(&pack).unwrap());
        }
        if path.contains("-1.bin") {
            return None;
        }
        let _ = wait.recv();
        Some(board_file(path, 3))
    });
    let dir = cache_dir("boards-failed-before", None);
    let (stats, changes) = start(&dir, &settings);
    next(&changes);
    next(&changes);
    assert!(matches!(boards_status(&stats), StatsStatus::Error { .. }));
    stats.wake.send(()).unwrap();
    next(&changes);
    assert_eq!(shown(&stats).1.as_deref(), Some("2"));
    assert_eq!(boards_status(&stats), StatsStatus::Loading);
    drop(go);
    next(&changes);
    assert_eq!(asked_of(&stats), Ok(3));
}

#[test]
fn a_server_not_reached_at_start_is_asked_again_soon() {
    let up = Cell::new(0);
    // Both the pack and then its boards fail once.
    let settings = serve(move |path| {
        let is_pack = path == "/api/pack";
        let asked = up.replace(up.get() + u32::from(is_pack));
        match is_pack {
            true => (asked > 0).then(|| serde_json::to_vec(&pack_with_boards("1")).unwrap()),
            false => (asked > 2).then(|| board_file(path, 3)),
        }
    });
    let soon = PACE.retrying_after(Duration::from_millis(5));
    let (tx, changes) = mpsc::channel();
    let on_change = move || tx.send(()).unwrap();
    let mut catalog = Catalog::bundled();
    catalog.set = SET;
    let dir = cache_dir("retry", None);
    let stats = Stats::start_at(soon, on_change, &dir, catalog.into(), &settings);
    while asked_of(&stats) != Ok(3) {
        next(&changes);
    }
}

#[test]
fn a_failed_refresh_keeps_the_pack_and_turning_stats_off_clears_it() {
    let broken = server(|| None);
    let dir = cache_dir("failed", Some((&broken, pack(SET, "cached"))));
    let (stats, changes) = start(&dir, &broken);
    next(&changes);
    let (status, patch) = shown(&stats);
    assert!(matches!(status, StatsStatus::Error { .. }), "{status:?}");
    assert_eq!(patch.as_deref(), Some("cached"));
    assert!(stats.builds("DA_Jinx19", &[]).is_some());

    let off = ServerSettings {
        server_url: "off".into(),
        ..ServerSettings::default()
    };
    stats.settings_changed(&broken, &off);
    next(&changes);
    assert_eq!(shown(&stats), (StatsStatus::Off, None));
    assert!(stats.builds("DA_Jinx19", &[]).is_none());
}
