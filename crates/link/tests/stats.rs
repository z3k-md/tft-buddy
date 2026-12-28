//! The stats pack: a real one (trimmed to two units' builds) parses and ranks as a player would
//! expect, and its cache refreshes with If-None-Match.

mod common;

use buddy_link::stats::builds;
use buddy_link::*;
use common::*;

fn pack() -> StatsPack {
    serde_json::from_str(&fixture("stats.json")).unwrap()
}

#[test]
fn a_real_pack_parses_and_keeps_every_field() {
    let text = fixture("stats.json");
    let back = through::<StatsPack>(&text).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(missing_in(&raw, &back), Vec::<String>::new());
    let p = pack();
    assert_eq!(p.problem(), None);
    assert!(p.comps.iter().all(|c| !c.lineups.is_empty()));
}

#[test]
fn the_cache_refreshes_with_its_etag_and_survives_a_server_that_is_down() {
    const ETAG: &str = "\"abc\"";
    let dir = temp_dir("stats-cache");
    let cache = StatsCache::new(dir.join(StatsCache::FILE));
    assert_eq!(cache.load(), None);
    let fake = Fake::start(vec![
        http(
            "200 OK",
            "application/json",
            &fixture("stats.json"),
            &[("etag", ETAG)],
        ),
        http("304 Not Modified", "", "", &[("etag", ETAG)]),
    ]);
    let client = fake.client();
    let (first, new) = cache.refresh(&client, cache.load()).unwrap();
    assert!(new);
    assert_eq!(first.etag.as_deref(), Some(ETAG));
    // Kept with its server, so another server never shows it.
    assert_eq!(first.server, client.base_url());
    assert_eq!(fake.next().header("if-none-match"), None);
    assert_eq!(cache.load().as_ref(), Some(&first));

    let (second, new) = cache.refresh(&client, cache.load()).unwrap();
    assert!(!new);
    assert_eq!(fake.next().header("if-none-match"), Some(ETAG));
    assert_eq!(second.pack, first.pack);

    let down = Client::new(ClientConfig::new(closed_port_url())).unwrap();
    assert!(
        cache
            .refresh(&down, cache.load())
            .unwrap_err()
            .is_unreachable()
    );
    assert_eq!(cache.load().map(|c| c.pack), Some(first.pack));
}

/// Installed copies hold files like this one: it must read back, and be written the same.
#[test]
fn the_file_on_disk_keeps_its_shape() {
    let path = temp_dir("stats-shape").join(StatsCache::FILE);
    let cache = StatsCache::new(&path);
    let rest = concat!(
        r#""etag":"\"abc\"","fetched_ms":1797000000000,"pack":{"schema":1,"set":19,"patch":"19.2","#,
        r#""platform":"na1","lobby_floor_score":0,"patch_start_ms":1,"newest_game_ms":2,"#,
        r#""generated_ms":3,"sampled_boards":4,"comps":[],"items":["DA_InfinityEdge"],"#,
        r#""builds":{"DA_Jinx19":[[0,0,0,5,20]]},"emblems":[],"explorer":null}}"#
    );
    let text = format!(r#"{{"server":"https://stats.example.com",{rest}"#);
    std::fs::write(&path, &text).unwrap();
    let cached = cache.load().unwrap();
    assert_eq!(cached.server, "https://stats.example.com");
    assert_eq!(cached.etag.as_deref(), Some("\"abc\""));
    assert_eq!(cached.fetched_ms, 1_797_000_000_000);
    assert_eq!(cached.pack.builds["DA_Jinx19"], [[0, 0, 0, 5, 20]]);
    std::fs::remove_file(&path).unwrap();
    cache.store(&cached).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    // One from before packs were kept with their server reads as no server's.
    std::fs::write(&path, format!("{{{rest}")).unwrap();
    assert_eq!(cache.load().unwrap().server, "");
    // One whose server left out the times nothing reads is read all the same.
    let times = r#""patch_start_ms":1,"newest_game_ms":2,"generated_ms":3,"#;
    std::fs::write(&path, text.replace(times, "")).unwrap();
    let without = cache.load().unwrap().pack;
    assert_eq!(
        (without.generated_ms, without.builds),
        (0, cached.pack.builds)
    );
    // One for another contract version isn't read.
    std::fs::write(&path, text.replace(r#""schema":1"#, r#""schema":2"#)).unwrap();
    assert_eq!(cache.load(), None);
}

#[test]
fn an_unusable_pack_is_refused_and_not_kept() {
    let cache = StatsCache::new(temp_dir("stats-bad").join(StatsCache::FILE));
    let mut bad = pack();
    bad.items.clear();
    let fake = Fake::start(vec![json_reply(
        "200 OK",
        &serde_json::to_string(&bad).unwrap(),
    )]);
    let e = cache.refresh(&fake.client(), None).unwrap_err();
    assert!(
        matches!(&e, LinkError::Decode(m) if m.starts_with("GET /api/pack: ") && m.contains("past the item list")),
        "{e:?}"
    );
    assert_eq!(cache.load(), None);
}

#[test]
fn a_pack_on_another_contract_version_is_refused_by_name() {
    let fake = Fake::start(vec![http(
        "200 OK",
        "application/json",
        r#"{"schema":2,"comps":"later"}"#,
        &[],
    )]);
    let e = fake.client().stats_pack(None).unwrap_err();
    assert!(
        matches!(
            e,
            LinkError::Schema {
                found: 2,
                expected: 1
            }
        ),
        "{e:?}"
    );
}

/// What `builds` answers for a few holdings, kept in `stats_builds.json` so the browser mock
/// (src/planner/mock.ts) shows Rust's own rows and types.check.ts holds the UI to their shape.
/// `BLESS=1 cargo test -p buddy-link --test stats` rewrites it after a deliberate change.
#[test]
fn the_builds_fixture_is_what_builds_answers() {
    let p = pack();
    let cases: [(&str, &[&str]); 7] = [
        ("DA_Kayle19", &[]),
        ("DA_Kayle19", &["DA_GuinsoosRageblade"]),
        (
            "DA_Kayle19",
            &["DA_GuinsoosRageblade", "DA_JeweledGauntlet"],
        ),
        (
            "DA_Kayle19",
            &["DA_GuinsoosRageblade", "DA_GuinsoosRageblade"],
        ),
        (
            "DA_Kayle19",
            &[
                "DA_GuinsoosRageblade",
                "DA_GuinsoosRageblade",
                "DA_JeweledGauntlet",
            ],
        ),
        ("DA_Jhin19", &[]),
        ("DA_Jhin19", &["DA_InfinityEdge"]),
    ];
    let now: Vec<serde_json::Value> = cases
        .iter()
        .map(|(unit, held)| {
            let held: Vec<String> = held.iter().map(|s| s.to_string()).collect();
            serde_json::to_value(builds(&p, unit, &held)).unwrap()
        })
        .collect();
    // As text: serde_json doesn't read every float back bit for bit.
    let now = serde_json::to_string_pretty(&now).unwrap() + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("stats_builds.json");
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&path, &now).unwrap();
    }
    let kept = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    assert!(
        kept == now,
        "stats_builds.json is out of date: rerun with BLESS=1"
    );
}
