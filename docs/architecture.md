# Architecture

A [Tauri](https://tauri.app) app: Rust does the work and Vue draws it.

```
game window ─▶ capture ─▶ vision (the shop) ─▶ planner ─▶ highlights over the shop
                      └─▶ gamestate (the match) ─▶ match ─▶ plan strip, Snapshot
catalog server ─▶ link (set data, stats) ─▶ planner ◀─▶ the panel
```

## Rust

| | |
| --- | --- |
| `src-tauri` | The app: windows, tray, hotkey, settings, updates, and the commands the UI calls |
| `crates/capture` | Captures the game window |
| `crates/vision` | Reads the shop, with the OS's text recognition |
| `crates/planner` | The planner core: catalog, plans, edits, highlights, team codes |
| `crates/link` | Set data, ranked stats and boards: downloads, cache and ranking |
| `crates/match` | What the app knows of the match, whatever found it out |
| `crates/gamestate` | The [screen reader](reader.md), the only source of match state so far |
| `crates/perf` | The performance log |
| `crates/cases` | Finds the unpublished screenshots some tests need |

## UI

| | |
| --- | --- |
| `src/panel` | The panel window and Settings |
| `src/planner` | The planner |
| `src/overlay` | The frames over the shop, and the Collab badge's card |
| `src/ticks` | The 2★ boxes on them |
| `src/button` | The floating hex |
| `src/strip` | The plan strip |
| `src/collab` | The Collab badge and its card |
| `src/update` | The card that counts down to an update |
| `src/stats` | Dev builds' debug panel |

## Also here

`data` is the bundled set data, `scripts` the checks and release tools, and `site` the website, which also passes on the update and stats addresses the app has built in.

## Rules

- Rust is the only writer of plan state. The UI sends edits and renders what comes back.
- Everything works offline on the bundled data. Nothing waits on the server.
- Features take a `MatchState` from `crates/match` and never use `crates/gamestate` directly.
- The app counts in pixels. Only the Mac files know points.
- [Working with the game](compliance.md) sets what may be read, shown and sent.
