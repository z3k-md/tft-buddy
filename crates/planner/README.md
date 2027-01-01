# buddy-planner

Plans and what a match means for them: the plans and their store, `plans.json`, the shop's marks, the
plan strip, Snapshot, the match's Collab group and ticks, and team codes. The champions, traits and
items are `buddy-set`'s `Catalog`. Portable: no Tauri, no Windows, no network, and it compiles to
WebAssembly. The doc comments are the spec: `cargo doc -p buddy-planner --open`.

## How the app uses it

```rust
// At start: the store, and where it's kept.
let (mut store, disk) = Disk::open(catalog, plans_path, now_ms);

// An edit from the UI.
let edit = store.prepare(args); // the revision the UI last saw, and the edit
let edit = edit.held_by(|team| …); // who of it has a full build, found off the store's lock
let report = store.edit(edit, now_ms)?;
if let Some(file) = store.unsaved() {
    let result = disk.write(&file); // off the store's lock too
    store.written(file.revision, result);
}

// The shop thread: one marker, fed every frame of the reader.
// `done`: the champions ticked off this match.
let wanted = Wanted::lit(store.lit()).without(done);
if let Some(marks) = marker.read(&wanted, &frame, now_ms) {
    // emit to the overlay
}
```

- **The store holds no file, clock or thread.** `PlanStore::new(catalog, None, now_ms)` is a planner
  in memory.
- **Every edit saves itself**: there is no unsaved working copy. A failed write never refuses an edit:
  the state says `dirty` with an `error`, and the next write tries again.
- **An edit is refused whole**, and one made against an old revision always is (`stale_revision`), so
  an index never hits the wrong unit.
- **Marks:** `ShopMarker::read` returns `None` for a frame that isn't newer than the last, and
  otherwise every mark to draw: it keeps one steady through shaky reads (`marks`).

## The UI's side

`src/contract.ts` is written from the Rust: the types that derive `TS`, every `#[tauri::command]`, the
events (`src-tauri/src/events.rs`) and a few constants. To change the contract, change the Rust and
run `BLESS=1 cargo test -p tft-buddy contract`; without `BLESS` that test fails while the file is out
of date, and the typecheck finds what the change breaks in the UI. A type only a command names is
listed in `src-tauri/src/contract.rs`. Bump `PLANS_FORMAT` if `plans.json` can't be read the old way:
an older app then keeps it aside as damaged.

snake_case fields; enums with data are internally tagged with `kind`; plain enums are snake_case
strings; `None` is `null`.

## Fixtures

The logic tests, Rust and TS, run on `tests/fixtures/` and on `setpack.set19.json`, which is
`crates/set`'s and which Rust's tests read with `buddy_set::testing`. It and `gamedata.set19.json`
are frozen copies of the bundled `data/` files, so refreshing `data/` for a patch changes no test;
the bundled files themselves get one structural test each (`crates/set/tests/catalog.rs`,
`crates/link/tests/setpack.rs`). `catalog.json` is a slice of the frozen set pack, and
`tests/store/catalog.rs` checks it against that pack. `team_codes.json` holds the team-code vectors
from docs/team-codes.md, read by `tests/store/team_codes.rs`. The rest are what Rust sends the UI in
cases its tests and its browser mock use, held to the types by `tests/fixtures.rs`; the marks in
`shop_scenarios.json` are checked against the real `ShopMarker` in `tests/store/marks.rs`.
`neighbours.json` holds the UI's hex neighbours to Rust's.
