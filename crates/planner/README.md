# buddy-planner

The planner core: plans and their store (edits, undo, auto-placement and
`plans.json`), which planned champions the shop marks, the shop marks themselves, what a match
has shown of its Collab group and which champions are ticked off in it (`this_match`), and team
codes. It also holds the types the Vue UI mirrors. The champions,
traits and items are `buddy-set`'s `Catalog`. Portable: no Tauri, no Windows, no network;
`cargo test -p buddy-planner` runs anywhere.

The doc comments are the spec: ordering, uniqueness, ranges and timing rules live on the types.
`cargo doc -p buddy-planner --open` to read them.

## How the app uses it

```rust
// At start: the catalog from the set pack in use (the cached one when newer, else
// `SetPack::bundled()`), then the store.
let catalog = Arc::new(Catalog::from_setpack(&setpack));
let mut store = PlanStore::open(catalog.clone(), plans_path, now_ms);

// An edit from the UI.
let team = store.team_of(&args.edit);
let holders = …; // who of it has a full build, found off the store's lock
let outcome = store.edit(args.expected_revision, args.edit, &holders, now_ms)?;
if let Some(pending) = store.pending_write() {
    let result = pending.write(); // off the store's lock
    store.written(pending.revision(), result);
}

// The shop thread: one matcher and one hold, fed every frame of the reader.
// `done`: the champions ticked off this match.
let wanted = Wanted::lit(&store.lit(), store.revision()).without(done);
if let Some(fresh) = matcher.accept(&wanted, &frame, now_ms) {
    let marks = hold.apply(&wanted, &frame, fresh, now_ms); // emit to the overlay
}
```

- **`PlanStore::open` never fails.** A missing `plans.json` starts one empty plan; a damaged one
  is copied to `plans.json.damaged` and the last good copy, `plans.json.bak`, loads instead.
  What happened shows in `PlanState::error`.
- **Writes are atomic** (temp file, `sync_all`, rename; the previous good file becomes
  `plans.json.bak`). An edit leaves the store `dirty`; its `PendingWrite` runs off the store's
  lock, after any write under way, and never puts an older revision over a newer. A failed write
  never refuses an edit: the state comes back `dirty` with an `error`, and the next pending write
  retries.
- **Edits are refused whole** with an `EditError` (`code` + one-line `message`); nothing
  changes and the revision stays. `stale_revision` means the UI should re-render from the
  latest state.
- **Marks:** `ShopMatcher::accept` returns `None` for a frame that isn't newer than the last
  accepted `(epoch, seq)`; otherwise the marks that frame's read supports. `MarkHold` keeps a
  mark through shaky reads for up to `HOLD_MS` (600 ms), and drops it on a reroll, a closed
  shop, a confident read of another unit, or a new `Wanted`. `Wanted` is the lit plans'
  champions (`shop`).
- **Team codes:** `PlanEdit::Import` takes pasted text; `PlanState::team_codes` has each
  open plan's code, always current. `team_code::{decode, encode, import, export}` are the pure
  functions underneath (docs/team-codes.md).

## The rule

**Only Rust writes plan state.** The UI sends `planner_edit { expected_revision, edit }` and
renders the `PlanState` it gets back (and every `planner://state`). An edit against an old
revision is refused (`stale_revision`), so an index never hits the wrong unit. Search and trait
tallies run in TS over the `Catalog`; they never change a plan. Every edit saves itself: there is
no unsaved working copy. The commands and events are listed in `api.rs`.

## JSON

snake_case fields; enums with data are internally tagged with `kind`; plain enums are snake_case
strings; `Option` is always present and `null` when empty.

## Fixtures

`tests/fixtures/`, listed with their shapes in `manifest.json`. Both sides parse every one:

- Rust, `tests/fixtures.rs`: each file parses and writes back to the same JSON, and every edit,
  error code and refusal appears in one; the expected `ShopMarks` are checked against the real
  `ShopMatcher` in `tests/store/marks.rs`.
- TS, `src/planner/contract/types.test.ts` (`bun test`) runs a validator per type over every file. The
  validators live in `src/planner/contract/types.check.ts`, where the compiler checks each against
  `types.ts` both ways (`bun run typecheck`).

`setpack.set19.json` and `gamedata.set19.json` are frozen copies of the bundled `data/` files.
The logic tests, Rust and TS, run on them, so refreshing `data/` for a patch changes no test; the
bundled files themselves get one structural test each (`crates/set/tests/catalog.rs`,
`crates/link/tests/setpack.rs`). `catalog.json` is a
slice of the frozen set pack, and `tests/store/catalog.rs` checks it against that pack. `team_codes.json`
holds the team-code vectors from docs/team-codes.md, read by `tests/store/team_codes.rs`.

To change the contract: change the Rust type, `types.ts`, its validator in `types.check.ts` and
the fixtures together, and bump `PLAN_SCHEMA` if stored plans can't be read the old way.
