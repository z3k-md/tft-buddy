# The screen reader

`crates/gamestate` reads the match off captured frames. Each module's own docs say how it works; this is how they fit.

## Frame to state

The app has one capture. The shop service (`src-tauri/src/live/service.rs`) gets the shop's rows of each frame first, and then the reader looks at the whole frame where the capture has it, up to 30 times a second, or 10 in a fight (`src-tauri/src/live/screen_reader.rs`).

With no match on and none loading for 10 seconds, and the last match over (its shop gone 75 seconds), the capture rests: no shop is copied or read, and one frame a second is looked at, only to see a match begin.

Every 100 ms a frame is looked at whole. In the frames between, a board that looks as it did when it was last read is the end of it; one that changed goes through the same steps:

1. **Gate** (`gate.rs`) tells what the frame shows and closes what isn't worth reading. The board opens only while planning on your own board with nothing over it. The trait list and augments open whenever you're on your own board. The rest opens in fights too.
2. **Ingress** finds the open parts' regions (`cut.rs`, positions in `layout.rs`). One that looks as it did when it was last read is skipped where it is; only the others are copied out of the frame.
3. **Pipelines** (`pipelines/`) read one region each, on a thread of its own (`hub.rs`).
4. **State** (`state/`) keeps each value's last trusted reading (`known.rs`) while it's covered or unreadable, with when it was last seen.
5. **Out** (`match_state.rs`): features get a `MatchState` (`crates/match`), with nothing in it of pixels or pipelines, as soon as the state knows something new and every 200 ms besides.

The shop comes to the state already read, by the shop service. Nothing uses the timer, gold, XP, streak and augments yet, so they're left unread until Settings' developer section turns them on (`Region::EXTRAS`, `read_extras`).

A change the game couldn't have made (`rules.rs`) needs a second reading that agrees. A capture restart or a new match (`matches.rs`) starts everything over.

## Players

`players/` knows each player by the picture of their name, in any script, so a row only has to be matched. Text recognition reads a name once, until it's settled. HP is read by the digits' shapes (`digits.rs`).

## Units

`units/` follows units from one board to the next (`follow.rs`) and names them three ways (`naming.rs`):

- **The shop** (`buys.rs`): a card that was bought.
- **Sight** (`sight.rs`): a small network, `sight.bin`, run in plain Rust on the picture under the unit's health bar. A unit's looks are averaged by the time they span, so looking more often doesn't make it surer. A champion it doesn't know well enough gets no name. A unit left standing that still looks the same keeps its last look for 3 seconds, as looking is most of what a board costs to read.
- **The trait list** (`list.rs`, and `lineup` for the sums): which champions fit the counts, given the units already named.

When they disagree and the trait list can't settle it, the unit gets no name. A wrong name is worse than none.

A unit whose health bar hasn't moved is who it was, whatever is over it: light, a panel, or another unit. Only looks that say someone else for as long as its name took to earn change that.

A unit in the player's hand is still where it was picked up until it's let go (`places.rs`), as it is for the game. So a spot has one unit, never two, and one put down on another changes places with it. The game outlines the hexes while a unit is in the hand (`pipelines/board/grid.rs`), and the bar that moves says which one. When a board first comes into sight with two units over one spot, neither is named until that's sure.

An arena can have its bench up to half a slot and more to a side of the usual place, so the bars over it say where it is (`pipelines/board/bench.rs`).

A Training Dummy is known by its picture like a champion. The Tower's grows with its health, so one dummy may stand taller than any champion does, and by that it's named the Tower.

Beach Pop's instruments have no health bar. `pipelines/board/instruments.rs` finds them by the lit hexes around them.

## Augments

`pipelines/augments` finds the strip of icons over the item bench and names each by its colour and picture, from `augments.json` and `augments.bin`. Run `bun scripts/augments.ts` when a patch adds some. Augments that share an icon are told apart by the round they were picked in.

## Tooltips and panels

A trait's tooltip and a unit's panel show only while the player has them open. A look at where the panel's bronze edge would be (`pipelines/tips.rs`) says so, before anything is cut.

- **Tooltips** (`pipelines/tips.rs`): the champions with the trait, each known by their portrait (`faces.rs`, `faces.bin`). Run `bun scripts/faces.ts` when `data/collab.json` or the set's art changes.
- **A unit's panel** (`pipelines/unit_panel.rs`): the unit's name, and whether Collab is among its traits. It says a unit is without Collab only when every trait line was read.

## Changing it

The locked cases (`tests/cases.rs`) are real crops and what they must read as. A change must keep them all right. They aren't published ([why](building.md#tests-on-real-screenshots)), and neither are the training and scoring tools.
