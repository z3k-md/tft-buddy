# Architecture

A [Tauri](https://tauri.app) app: Rust does the work and Vue draws it.

```
game window ─▶ capture ─▶ vision (the shop) ─▶ planner ─▶ highlights over the shop
                      └─▶ gamestate (the match) ─▶ match ─▶ plan strip, Snapshot
catalog server ─▶ link (set data, stats) ─▶ the panel ◀─▶ planner

set: the champions, traits and items they all name
```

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
| `crates/planner` | The planner core: plans, edits, highlights, team codes |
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
| `src/planner` | The planner: `board`, the `finder`'s tabs, the `explorer`, the `search` both read typed text with, the set's `rules`, its `gametext`, `tips`, the `parts` they share, the `bridge` to Rust, and the `mock` app it runs on in a browser and in tests |
| `src/contract.ts` | What crosses between Rust and the UI, written from the Rust by a test in `src-tauri/src/contract.rs` |
| `src/ui` | What any window can use |
| `src/overlay` | The frames over the shop, and the Collab badge's card |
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
