# Building

## Windows

You need Windows 10 1903 or later and:

- the MSVC C++ build tools
- [rustup](https://rustup.rs) (`rust-toolchain.toml` picks the version)
- [Bun](https://bun.sh)
- Node 22.14 or later, which the typecheck needs

```sh
bun install
bun run dev      # the app, with hot reload
bun run check    # every check: format, types, lint, tests
bun run build    # the installer, in target/release/bundle/nsis
bun run vite     # the planner alone in a browser, on mock data: http://localhost:1430
```

Run `check` from Git Bash. In PowerShell, `bash` is WSL's, which can't check the Windows code.

Without TFT running, open the planner from the tray. The shop highlights need the game.

## Mac

The Mac build compiles, but nobody has run it on a Mac yet. It needs Apple silicon and macOS 14.

1. Install Xcode's command line tools, rustup, Bun and Node.
2. Run `bun install`, then `bun run dev`.
3. Allow Screen Recording when macOS asks, then start the app again.

An unsigned build loses that permission each time it's rebuilt: remove it in System Settings and allow it again.

The app finds the game by its app name (`MAC_GAME_NAMES` in `crates/capture/src/lib.rs`). `cargo run -p buddy-capture --example apps` lists the names on screen, and `TFT_BUDDY_GAME=<name>` makes a dev build take another app for the game.

From Windows, `rustup target add aarch64-apple-darwin` makes `bun run check` lint the Mac code too.

## Linux

Everything but capture and text recognition is portable: `cargo test --workspace --exclude tft-buddy`.

## Tests on real screenshots

Some reader tests need parts of real screenshots. Those show other players' names, so they aren't published, and the tests pass without running when they're missing.

## Dev builds

Dev builds don't update themselves or start with Windows. They also have:

- a debug panel over the game, with what the [screen reader](reader.md) knows
- crops of the screen, saved to test the reader with
- a performance log: turn it on in Settings and play, and each run of the game leaves one, the newest 300 kept. `bun scripts/perf.ts` sums up the newest; `--all --by match` or `--by commit` compares them, `--by scene` tells the fights from the rest, `--by panel` or `--panel closed` the time with the planner open from the time without, and `--json` is for other tools
- a rehearsal of an update: Check for updates in Settings always finds one, which waits out a game, counts down and installs nothing

What they save is in `%LOCALAPPDATA%\md.zee.tftbuddy` (`~/Library/Caches/md.zee.tftbuddy` on a Mac).

## Set data

`data/setpack.json` is the set's champions, traits and items, and `data/gamedata.json` the game's tooltip text. Don't edit either by hand. To refresh the text for Set 19:

```sh
curl -sS -o /tmp/gd.json "$(cargo run -q -p buddy-link --example gamedata -- --url 19)"
cargo run -q -p buddy-link --example gamedata -- /tmp/gd.json 19 > data/gamedata.json
```

`bun scripts/augments.ts` rebuilds the augment icons the reader knows, and `bun scripts/faces.ts` the champion portraits.
