# TFT Buddy - The Smarter, Faster In-Game Team Planner

[![TFT's own planner and TFT Buddy, over the same game](docs/images/planner.webp)](https://tftbuddy.zee.md)

## Features

TFT Buddy fully replaces the in-game team planner. Look up stats, check the meta, and rework your plan without leaving the game.

- **Search** any champion, item, trait, or comp
- **Meta comps** always up to date with the latest ranked stats
- **Shop highlights** for multiple comps, with a 2★ box to turn off each champion
- **Snapshot** your current board into the planner and explore multiple lines
- **Emblems, Collab, and Smeech:** find the quickest unlocks and the best cap-outs

And much, much more.

**No ads. No accounts. No data collection.**

## Getting started

1. Install the [latest version](https://github.com/z3k-md/tft-buddy/releases/latest) for Windows. Mac is coming soon.
2. In a game, click the gold hex or press `Ctrl+H`.

\* Windows will warn about an unknown publisher. Choose **More info**, then **Run anyway**.

## How it works

TFT Buddy is a [Tauri](https://tauri.app) app. It runs a lightweight Rust binary as a background process in your system tray and draws its overlay in windows on top of the game using your system's own web view.

### Built to work alongside Riot Vanguard

**It never touches the game.** It does not open the game process or inject anything into it. It does not read memory or game files, or send any input. All UI is rendered in ordinary windows on top of the game, never inside it. Game state is captured through classical image processing and text recognition, as well as a custom-trained convolutional net, all of which runs locally on your computer and requires minimal system resources.

[What it reads, shows, and sends](docs/compliance.md) has the details.

## Development

See [Building](docs/building.md) to run it yourself, and the [docs](docs/README.md) for the rest.

## License

[MIT](LICENSE). Game art and names belong to Riot Games.

TFT Buddy isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
