//! The cache of a server payload: on disk, and refreshed with If-None-Match.

mod common;

use buddy_link::*;
use buddy_set::SetPack;
use common::*;

const ETAG: &str = "\"3pg3uonzz5731\"";

#[test]
fn refreshes_with_the_cached_etag_and_keeps_its_copy_when_the_server_is_down() {
    let dir = temp_dir("refresh");
    let cache = Cache::<SetPack>::new(&dir);
    assert_eq!(cache.load(), None);
    let fake = Fake::start(vec![
        http(
            "200 OK",
            "application/json",
            &fixture("setpack.json"),
            &[("etag", ETAG)],
        ),
        http("304 Not Modified", "", "", &[("etag", ETAG)]),
    ]);
    let client = fake.client();

    let (first, new) = cache.refresh(&client).unwrap();
    assert!(new);
    assert_eq!(first.etag.as_deref(), Some(ETAG));
    assert_eq!(first.pack, setpack());
    assert_eq!(cache.load().as_ref(), Some(&first));
    let seen = fake.next();
    assert_eq!(
        (seen.method.as_str(), seen.target.as_str()),
        ("GET", "/api/setpack")
    );
    assert_eq!(seen.header("accept"), Some("application/json"));
    assert_eq!(seen.header("if-none-match"), None);

    let old = Cached {
        fetched_ms: 1,
        ..first.clone()
    };
    cache.store(&old).unwrap();
    let (second, new) = cache.refresh(&client).unwrap();
    assert!(!new);
    assert_eq!(fake.next().header("if-none-match"), Some(ETAG));
    assert_eq!(second.pack, first.pack);
    assert!(second.fetched_ms > 1, "confirmed current just now");
    assert_eq!(cache.load().as_ref(), Some(&second));

    let down = Client::new(&closed_port_url()).unwrap();
    let e = cache.refresh(&down).unwrap_err();
    assert!(e.is_unreachable(), "{e:?}");
    assert_eq!(cache.load(), Some(second));
}

#[test]
fn a_stats_pack_is_good_only_for_the_server_and_route_it_came_from() {
    let cache = Cache::<StatsPack>::new(&temp_dir("server"));
    let pack = || {
        let etag = [("etag", ETAG)];
        http("200 OK", "application/json", &fixture("stats.json"), &etag)
    };
    let ours = Fake::start(vec![pack()]);
    let (got, _) = cache.refresh(&ours.client()).unwrap();
    assert_eq!(ours.next().target, "/api/pack");
    assert_eq!(got.server.as_ref(), Some(&ours.url));
    let kept = cache.load_from(&ours.client(), "/api/pack");
    assert_eq!(kept.as_ref(), Some(&got));

    let masters = "/api/packs/master-na-euw-kr";
    assert_eq!(cache.load_from(&ours.client(), masters), None);
    let other = Fake::start(vec![pack()]);
    assert_eq!(cache.load_from(&other.client(), "/api/pack"), None);
    // Its ETag would say another server's pack is the one kept.
    cache.refresh(&other.client()).unwrap();
    assert_eq!(other.next().header("if-none-match"), None);
}

#[test]
fn part_of_the_sample_is_kept_with_where_it_came_from() {
    let cache = Cache::<StatsPack>::new(&temp_dir("sample"));
    let sample = Sample {
        by: RankedBy::Lobby,
        rank: Rank::Master,
        regions: vec![Region::Na, Region::Kr],
    };
    let route = StatsPack::route(&sample);
    let mut pack: StatsPack = serde_json::from_str(&fixture("stats.json")).unwrap();
    pack.rank = Some(Rank::Master);
    pack.rank_by = RankedBy::Lobby;
    pack.average = Some(SampleAverage {
        avg_place: 4.37,
        top4_rate: 0.53,
        win_rate: 0.14,
    });
    let fake = Fake::start(vec![json_reply(
        "200 OK",
        &serde_json::to_string(&pack).unwrap(),
    )]);
    let (got, _) = cache.refresh_at(&fake.client(), &route).unwrap();
    assert_eq!(fake.next().target, "/api/packs/lobby-master-na-kr");
    assert_eq!(got.route.as_ref(), Some(&route));
    assert_eq!(got.pack, pack);
    assert_eq!(cache.load_from(&fake.client(), &route), Some(got));
}

#[test]
fn a_pack_an_older_build_kept_is_fetched_again_though_the_servers_is_unchanged() {
    let cache = Cache::<StatsPack>::new(&temp_dir("older-build"));
    let fake = Fake::start(vec![
        json_reply("200 OK", &fixture("stats.json")),
        http("304 Not Modified", "", "", &[("etag", ETAG)]),
    ]);
    let keep = |finishes| {
        let kept = Cached {
            server: Some(fake.url.clone()),
            route: None,
            etag: Some(ETAG.into()),
            fetched_ms: 1,
            pack: StatsPack {
                collab: Some(vec![]),
                finishes,
                ..serde_json::from_str(&fixture("stats.json")).unwrap()
            },
        };
        cache.store(&kept).unwrap();
    };
    // That build didn't know of finishes, so its copy is without them.
    keep(None);
    cache.refresh(&fake.client()).unwrap();
    assert_eq!(fake.next().header("if-none-match"), None);
    keep(Some(vec![]));
    let (_, new) = cache.refresh(&fake.client()).unwrap();
    assert_eq!(fake.next().header("if-none-match"), Some(ETAG));
    assert!(!new);
}

#[test]
fn an_unusable_payload_is_refused_from_the_server_and_from_disk() {
    let cache = Cache::<StatsPack>::new(&temp_dir("unusable"));
    let mut bad: StatsPack = serde_json::from_str(&fixture("stats.json")).unwrap();
    bad.items.clear();
    let damaged = Cached {
        server: None,
        route: None,
        etag: None,
        fetched_ms: 1,
        pack: bad.clone(),
    };
    cache.store(&damaged).unwrap();
    assert_eq!(cache.load(), None);
    let fake = Fake::start(vec![json_reply(
        "200 OK",
        &serde_json::to_string(&bad).unwrap(),
    )]);
    let e = cache.refresh(&fake.client()).unwrap_err();
    assert!(
        matches!(&e, LinkError::Decode(m) if m.starts_with("GET /api/pack: ") && m.contains("past the item list")),
        "{e:?}"
    );
}

#[test]
fn a_set_pack_without_champions_doesnt_displace_the_one_kept() {
    let cache = Cache::<SetPack>::new(&temp_dir("no-champions"));
    let mut empty = setpack();
    empty.units.clear();
    let fake = Fake::start(vec![
        json_reply("200 OK", &fixture("setpack.json")),
        json_reply("200 OK", &serde_json::to_string(&empty).unwrap()),
    ]);
    let (kept, _) = cache.refresh(&fake.client()).unwrap();
    let e = cache.refresh(&fake.client()).unwrap_err();
    assert!(
        matches!(&e, LinkError::Decode(m) if m.contains("no champions")),
        "{e:?}"
    );
    assert_eq!(cache.load(), Some(kept));
}

#[test]
fn an_older_set_pack_doesnt_displace_the_one_kept() {
    let cache = Cache::<SetPack>::new(&temp_dir("older-set-pack"));
    let built = |generated_ms| {
        let pack = SetPack {
            generated_ms,
            ..setpack()
        };
        json_reply("200 OK", &serde_json::to_string(&pack).unwrap())
    };
    let fake = Fake::start(vec![built(20), built(5), built(21)]);
    let (kept, _) = cache.refresh(&fake.client()).unwrap();
    assert_eq!(
        cache.refresh(&fake.client()).unwrap(),
        (kept.clone(), false)
    );
    assert_eq!(cache.load(), Some(kept));
    cache.refresh(&fake.client()).unwrap();
    assert_eq!(cache.load().unwrap().pack.generated_ms, 21);
}

#[test]
fn a_304_nobody_asked_for_is_an_error() {
    let cache = Cache::<StatsPack>::new(&temp_dir("304"));
    let unasked = || http("304 Not Modified", "", "", &[]);
    let fake = Fake::start(vec![unasked(), unasked()]);
    let ask = || cache.refresh(&fake.client()).unwrap_err().to_string();
    assert_eq!(ask(), "The server answered 304 Not Modified.");
    assert_eq!(cache.load(), None);
    // Nor does it confirm the copy an older build kept, whose ETag wasn't sent.
    let old = Cached {
        server: Some(fake.url.clone()),
        route: None,
        etag: Some(ETAG.into()),
        fetched_ms: 1,
        pack: StatsPack {
            finishes: None,
            ..serde_json::from_str(&fixture("stats.json")).unwrap()
        },
    };
    cache.store(&old).unwrap();
    assert_eq!(ask(), "The server answered 304 Not Modified.");
    assert_eq!(cache.load(), Some(old));
}

#[test]
fn a_payload_that_cant_be_written_is_still_returned() {
    // The cache folder's place is taken by a file.
    let folder = temp_dir("unwritable").join("cache");
    std::fs::write(&folder, b"in the way").unwrap();
    let cache = Cache::<SetPack>::new(&folder);
    let fake = Fake::start(vec![json_reply("200 OK", &fixture("setpack.json"))]);
    let (got, new) = cache.refresh(&fake.client()).unwrap();
    assert!(new);
    assert_eq!(got.pack, setpack());
    assert_eq!(cache.load(), None);
}

// Installed copies hold files like the next two: they must read back, and be written the same.

#[test]
fn the_set_packs_file_keeps_its_shape() {
    let dir = temp_dir("setpack-shape");
    let (cache, path) = (Cache::<SetPack>::new(&dir), dir.join("setpack.json"));
    let text = concat!(
        r#"{"etag":"\"3pg3uonzz5731\"","fetched_ms":1797000000000,"pack":{"schema":1,"set":19,"#,
        r#""version":"16.23.1","generated_ms":5,"units":[{"id":"DA_Vi19","name":"Vi","base_name":"Vi","#,
        r#""cost":1,"traits":[],"icon":null,"range":1,"footprint":1,"role":null,"planner_id":null}],"#,
        r#""traits":[],"items":[]}}"#
    );
    std::fs::write(&path, text).unwrap();
    let cached = cache.load().unwrap();
    assert_eq!(cached.etag.as_deref(), Some(ETAG));
    assert_eq!(cached.fetched_ms, 1_797_000_000_000);
    assert_eq!((cached.pack.set, cached.pack.generated_ms), (19, 5));
    std::fs::remove_file(&path).unwrap();
    cache.store(&cached).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn the_stats_packs_file_keeps_its_shape() {
    let dir = temp_dir("stats-shape");
    let (cache, path) = (Cache::<StatsPack>::new(&dir), dir.join("stats.json"));
    let rest = concat!(
        r#""etag":"\"abc\"","fetched_ms":1797000000000,"pack":{"schema":1,"set":19,"patch":"19.2","#,
        r#""platform":"na1","lobby_floor_score":0,"rank_by":"player","patch_start_ms":1,"newest_game_ms":2,"#,
        r#""generated_ms":3,"sampled_boards":4,"comps":[],"items":["DA_InfinityEdge"],"#,
        r#""builds":{"DA_Jinx19":[[0,0,0,5,20]]},"emblems":[],"#,
        r#""collab":[{"unit_ids":["DA_Gnar19"],"late":{"collab":[1,0,0,0,0,0,0,0],"others":[0,0,0,0,0,0,0,1]}}],"#,
        r#""finishes":[{"unit_ids":["DA_Sona19"],"count":3,"wins":1,"top2":2}],"#,
        r#""explorer":null}}"#
    );
    let text = format!(r#"{{"server":"https://stats.example.com",{rest}"#);
    std::fs::write(&path, &text).unwrap();
    let cached = cache.load().unwrap();
    assert_eq!(cached.server.as_deref(), Some("https://stats.example.com"));
    assert_eq!(cached.etag.as_deref(), Some("\"abc\""));
    assert_eq!(cached.fetched_ms, 1_797_000_000_000);
    std::fs::remove_file(&path).unwrap();
    cache.store(&cached).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    // One from before packs were kept with their server reads as no server's.
    std::fs::write(&path, format!("{{{rest}")).unwrap();
    assert_eq!(cache.load().unwrap().server, None);
    // One whose server left out the times nothing reads is read all the same.
    let times = r#""patch_start_ms":1,"newest_game_ms":2,"generated_ms":3,"#;
    std::fs::write(&path, text.replace(times, "")).unwrap();
    assert_eq!(cache.load().unwrap().pack.builds, cached.pack.builds);
    // So is one from before packs had finishes, when Collab was told by breakpoint.
    let finishes = r#""finishes":[{"unit_ids":["DA_Sona19"],"count":3,"wins":1,"top2":2}],"#;
    let late = r#""late":{"collab":[1,0,0,0,0,0,0,0],"others":[0,0,0,0,0,0,0,1]}"#;
    let steps = r#""steps":[{"at":3,"count":10,"avg_place":4.5}]"#;
    std::fs::write(&path, text.replace(finishes, "").replace(late, steps)).unwrap();
    let before = cache.load().unwrap().pack;
    assert_eq!(before.late_collab(&["DA_Gnar19".into()]), None);
    assert_eq!((before.finishes, before.items), (None, cached.pack.items));
    // One for another contract version isn't read.
    std::fs::write(&path, text.replace(r#""schema":1"#, r#""schema":2"#)).unwrap();
    assert_eq!(cache.load(), None);
}
