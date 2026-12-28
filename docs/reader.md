# The screen reader

`crates/gamestate` reads the match off captured frames. Each module's own docs say how it works; this is how they fit.

## Frame to state

1. **Gate** (`gate.rs`) tells what the frame shows and closes what isn't worth reading. The board opens only while planning on your own board with nothing over it. The trait list and augments open whenever you're on your own board. The rest opens in fights too.
2. **Ingress** cuts the open parts into regions (`cut.rs`, positions in `layout.rs`) and drops the frame.
3. **Pipelines** (`pipelines/`) read one region each, on a thread of its own (`hub.rs`).
4. **State** (`state.rs`) keeps each value's last trusted reading (`known.rs`) while it's covered or unreadable, with when it was last seen.
5. **Out** (`match_state.rs`): features get a `MatchState` (`crates/match`), with nothing in it of pixels or pipelines.

A change the game couldn't have made (`rules.rs`) needs a second reading that agrees. A capture restart or a new match (`matches.rs`) starts everything over.

## Players

`roster.rs` knows each player by the picture of their name, in any script, so a row only has to be matched. Text recognition reads a name once, until it's settled. HP is read by the digits' shapes (`digits.rs`).

## Units

`units/` follows units from one board to the next (`follow.rs`) and names them three ways (`naming.rs`):

- **The shop:** a card that was bought.
- **Sight** (`sight.rs`): a small network, `sight.bin`, run in plain Rust on the picture under the unit's health bar. A unit's looks are averaged. A champion it has seen too little of gets no name.
- **The trait list** (`lineup.rs`): which champions fit the counts, given the units already named.

When they disagree and the trait list can't settle it, the unit gets no name. A wrong name is worse than none.

A named unit keeps its name while it stays put, through looks that show no one in particular.

A Training Dummy is known by its picture like a champion. The Tower's grows with its health, so one dummy may stand taller than any champion does, and by that it's named the Tower.

Beach Pop's instruments have no health bar. `pipelines/board/instruments.rs` finds them by the lit hexes around them.

## Augments

`pipelines/augments.rs` finds the strip of icons over the item bench and names each by its colour and picture, from `augments.json` and `augments.bin`. Run `bun scripts/augments.ts` when a patch adds some. Augments that share an icon are told apart by the round they were picked in.

## Changing it

The locked cases (`tests/cases.rs`) are real crops and what they must read as. A change must keep them all right. They aren't published ([why](building.md#tests-on-real-screenshots)), and neither are the training and scoring tools.
