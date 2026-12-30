# TFT Buddy

**The Smarter, Faster In-Game Team Planner**

[![TFT's own planner and TFT Buddy, over the same game](docs/images/planner.webp)](https://tftbuddy.zee.md)

## Features

- Highlight two plans in the shop at once, each in its own color
- Turn off a champion's highlight once it's 2★
- Search champions, items, traits, and comps in one place
- Try any ranked comp on your board, with its items, emblems, and swaps
- See how champions, items, traits, and comps place by final level and stars
- Plan your positioning, with comps laid out the way players place them
- Find the shortest route to Smeech
- See how your match's Collab places, and the best boards to end on with Sona
- Snapshot your board from the game, emblems included
- Save comps, and import and export team codes

**No ads. No accounts. No data collection.**

## Getting started

1. Install the [latest version](https://github.com/z3k-md/tft-buddy/releases/latest) for Windows. Mac is coming soon.
2. In a game, click the gold hex or press `Ctrl+H`.

\* Windows will warn about an unknown publisher. Choose **More info**, then **Run anyway**.

## How it works

TFT Buddy is a [Tauri](https://tauri.app) app. It runs from the system tray and draws its overlay in windows on top of the game using your system's own web view.

**It never touches the game.** It does not open the game's process, read its memory or files, or send it any input. Instead, it follows the game by screen capture, the way a streaming app such as OBS does.

The game state is captured through classical image processing and text recognition, as well as a custom-trained convolutional net, all of which runs locally on your computer and requires minimal system resources.

[What it reads, shows, and sends](docs/compliance.md) has the details.

## Development

See [Building](docs/building.md) to run it yourself, and the [docs](docs/README.md) for the rest.

## License

[MIT](LICENSE). Game art and names belong to Riot Games.

TFT Buddy isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
