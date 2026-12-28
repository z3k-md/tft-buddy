//! The set pack cache: on disk, and refreshed with If-None-Match.

mod common;

use std::path::Path;

use buddy_link::*;
use common::*;

const ETAG: &str = "\"3pg3uonzz5731\"";

/// The cache under its usual file name in `dir`, as the app keeps it.
fn cache_in(dir: impl AsRef<Path>) -> SetPackCache {
    SetPackCache::new(dir.as_ref().join(SetPackCache::FILE))
}

#[test]
fn ignores_a_cache_for_another_contract_version() {
    let cache = cache_in(temp_dir("setpack-foreign"));
    let mut pack = setpack();
    pack.schema = SCHEMA + 1;
    let other = CachedPack {
        etag: None,
        fetched_ms: 1,
        pack,
    };
    cache.store(&other).unwrap();
    assert_eq!(cache.load(), None);
}

/// Installed copies hold files like this one: it must read back, and be written the same.
#[test]
fn the_file_on_disk_keeps_its_shape() {
    let path = temp_dir("setpack-shape").join(SetPackCache::FILE);
    let cache = SetPackCache::new(&path);
    let text = concat!(
        r#"{"etag":"\"3pg3uonzz5731\"","fetched_ms":1797000000000,"pack":{"schema":1,"set":19,"#,
        r#""version":"16.23.1","generated_ms":5,"units":[],"traits":[],"items":[]}}"#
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
fn a_304_with_nothing_cached_is_an_error() {
    let cache = cache_in(temp_dir("setpack-304"));
    let fake = Fake::start(vec![http("304 Not Modified", "", "", &[])]);
    let e = cache.refresh(&fake.client()).unwrap_err();
    assert_eq!(
        e.to_string(),
        "the server sent something unexpected: GET /api/setpack answered 304 to a request without an ETag"
    );
    assert_eq!(cache.load(), None);
}

#[test]
fn a_pack_that_cant_be_written_is_still_returned() {
    let dir = temp_dir("setpack-unwritable");
    // The cache folder's place is taken by a file.
    std::fs::write(dir.join("cache"), b"in the way").unwrap();
    let cache = cache_in(dir.join("cache"));
    let fake = Fake::start(vec![json_reply("200 OK", &fixture("setpack.json"))]);
    let (got, new) = cache.refresh(&fake.client()).unwrap();
    assert!(new);
    assert_eq!(got.pack, setpack());
    assert_eq!(cache.load(), None);
}

#[test]
fn refreshes_with_the_cached_etag() {
    let dir = temp_dir("setpack-refresh");
    let cache = cache_in(&dir);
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

    let (second, new) = cache.refresh(&client).unwrap();
    assert!(!new);
    assert_eq!(fake.next().header("if-none-match"), Some(ETAG));
    assert_eq!(second.pack, first.pack);
    assert!(second.fetched_ms >= first.fetched_ms);
    assert_eq!(cache.load(), Some(second));
}
