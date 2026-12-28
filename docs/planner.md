# The planner

How the planner and the highlights behave. The code is `src/planner` and `crates/planner`.

**Principles**

- Works offline, and plans stay on the computer.
- A wrong highlight is worse than a missing one.
- Planning never depends on reading the screen.
- Opens in under 100 ms and answers a key press in under 16 ms.

## Opening it

The gold hex or `Ctrl+H` opens it on your plan, and `Ctrl+S` on your board in the game. `Esc`, `Ctrl+H` or a click on the game closes it and gives TFT the keyboard back. With TFT closed, it opens from the tray. Both shortcuts can be changed in Settings.

The hex can be dragged anywhere and remembers its spot. Clicking it doesn't take the keyboard from TFT.

## Search

- Exact names first, then prefixes, parts of names, nicknames (`tf`) and traits.
- `1` to `7` filter by cost. `@` finds emblems.
- `Enter` adds the top result and clears the box. `Shift+Enter` keeps the search.
- Comps that match show under the champions. `Tab` jumps to them.

## Board

- New units are placed by role: melee in front, ranged at the back.
- Drag to move or swap. Right-click removes. `Backspace` in an empty search removes the last one.
- `Ctrl+Z` undoes, as far back as you like.
- Plans hold no items and no star levels.
- An emblem adds one to its trait. Copies add up.
- Each champion counts once toward a trait, K/DA included, as in the game's planner.
- Summons appear by themselves when their trait reaches its count, and never count as units.
- Baron takes two team slots.

## Your board

- `Ctrl+S` copies your board in the game into **My board**. Press it again for a new copy; undo brings back the one before.
- The highlights stay on your plan. **Make it the plan** moves them to the board.
- `Ctrl+H` goes back to the plan, and so does closing the planner.

## Plans

- One plan decides the highlights: the last one you opened or made.
- `Ctrl+Shift+S` saves a copy.
- Naming a plan saves it. The others last until the match is over.
- Each match starts on an empty board. A comp built in the queue is kept for it.
- Plans are in `%APPDATA%\md.zee.tftbuddy\plans.json`, with a backup of the last good copy.
- [Team codes](team-codes.md) can be pasted in and copied out.

## Stats

- **Meta** lists the comps played this patch. Click one for its board, items, emblems and swaps. **Add** makes it a plan.
- Click a champion on the board for its best builds and items. Click items it holds to rank around them.
- An emblem's arrow shows the comps and champions that did best with it.
- Rows rank by how much better they placed, less for few games.

## Highlights

- A card is framed when its name reads exactly as a champion in the plan, duplicates included, on the first reading that says so.
- A changed card loses its frame before its new name is read. An unchanged one keeps it through missed readings for up to 600 ms.
- A hidden shop clears after 50 ms. If readings stop, everything clears after 250 ms.
- An "Akali" card gets a small `?` when only one of the two Akalis is planned.
- The 2★ box stops a champion's highlights until the next match. Its tick on the board brings them back.
- A click on a box within 250 ms of its card changing is ignored, so a reroll under the cursor ticks nothing.
- Right-click the hex, or use Highlights in the planner, to turn them all off.

## Collab

Set 19 gives Collab to one of 40 groups of champions each match. Hover Collab in the game's trait list and its tooltip settles the group at once. Until then, the traits on the shop's cards and in the panel of each unit you right-click rule groups out until one is left. Once few are left, the Traits tab shows who's in all of them, and dims who's only in some. You can also pick the group there.
