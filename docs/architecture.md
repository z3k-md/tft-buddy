# Architecture

A [Tauri](https://tauri.app) app: Rust does the work and Vue draws it.

```
game window ─▶ capture ─▶ vision (the shop) ─▶ planner ─▶ marks over the shop
                      └─▶ gamestate (the match) ─▶ match ─▶ plan strip, Snapshot
catalog server ─▶ link (set data, stats) ─▶ the panel ◀─▶ planner

set: the champions, traits and items they all name
```

Three folders are called planner. `crates/planner` owns the plans and their rules. `src-tauri/src/planner` runs them in the app: it saves the plans, tells them what happens in the game and tells the windows what changed. `src/planner` is the screen.

## From pixels to mark

What happens to a shop card, up to 60 times a second. The [screen reader](reader.md) has a path of its own.

1. **Capture.** `crates/capture` copies the part of each frame that has the shop in it. `src-tauri/src/live/service.rs` passes the newest to the shop's thread, `src-tauri/src/live/shop_worker.rs`.
2. **Read.** `crates/vision/src/shop.rs` compares each card with how it looked before. A new card's old mark goes at once, and its name is read. The five cards (`CardRead`) make a `ShopRead`.
3. **Name.** `src-tauri/src/planner/shop_feed.rs` looks each name up in the catalog. The card becomes a `SlotRead`, whose `ShopSlot` lists the champions it could be, or says the slot is empty. Five make a `ShopFrame`, numbered so that a late one never replaces a newer one.
4. **Note.** `src-tauri/src/planner/this_match.rs` learns from it whether a match began or ended, and who has Collab.
5. **Mark.** `ShopMarker` in `crates/planner/src/marks.rs` makes a `ShopMark` for each card whose champion is in a lit plan and not ticked off. It keeps the mark when a reading or two fails.
6. **Draw.** `src-tauri/src/planner/marks.rs` sends the marks when they change. `src/overlay` draws the frames, and `src/ticks` the 2★ boxes.

[The glossary](glossary.md) has the words used here.

## Rust

| | |
| --- | --- |
| `src-tauri` | The app: tray, settings, updates, and the commands the UI calls |
| `src-tauri/src/windows` | The windows over the game, what they share, and the hotkeys |
| `src-tauri/src/live` | The game as it's played: the capture and the readers on it |
| `src-tauri/src/planner` | The plans, the shop marks and the player's board, for the windows |
| `src-tauri/src/data` | Set data, icons, game text and stats, kept on disk |
| `src-tauri/src/dev` | What dev builds record |
| `crates/capture` | Captures the game window |
| `crates/vision` | Reads the shop, with the OS's text recognition |
| `crates/set` | The set being played: its catalog, the names on shop cards, the Collab groups. All that a new set changes, with `data` |
| `crates/planner` | The planner core: plans, edits, shop marks, team codes |
| `crates/link` | Set data, ranked stats and boards: downloads, cache and ranking |
| `crates/match` | What the app knows of the match, whatever found it out |
| `crates/gamestate` | The [screen reader](reader.md), the only source of match state so far |
| `crates/system` | Files written whole, the time, and on Windows its runtime |
| `crates/perf` | The performance log |
| `crates/cases` | Finds the unpublished screenshots some tests need |
| `crates/harness` | The planner and the stats as WebAssembly, for the UI in a plain browser and its tests. Never in the app |

## UI

| | |
| --- | --- |
| `src/panel` | The panel window and Settings |
| `src/planner` | The planner: `board`, the `finder`'s tabs, the `explorer`, the `search` both read typed text with, the `drag` of a champion onto the board, the set's `rules`, its `gametext`, `tips`, the `parts` they share, the `bridge` to Rust, and the `mock` app it runs on in a browser and in tests |
| `src/contract.ts` | What crosses between Rust and the UI, written from the Rust by a test in `src-tauri/src/contract.rs` |
| `src/ui` | What any window can use |
| `src/art` | The icon of each champion, trait and item |
| `src/overlay` | The shop marks, and the Collab badge's card |
| `src/ticks` | The 2★ boxes on them |
| `src/button` | The floating hex |
| `src/strip` | The plan strip |
| `src/collab` | The Collab badge and its card |
| `src/update` | The card that counts down to an update |
| `src/debug` | Dev builds' debug panel |

## Also here

`data` is the bundled set data, `scripts` the checks and release tools, and `site` the website, which also passes on the update and stats addresses the app has built in.

## Rules

- Rust is the only writer of plan state. The UI sends edits and renders what comes back.
- Everything works offline on the bundled data. Nothing waits on the server.
- Features take a `MatchState` from `crates/match` and never use `crates/gamestate` directly.
- The app counts in pixels. Only the Mac files know points.
- [Working with the game](compliance.md) sets what may be read, shown and sent.
