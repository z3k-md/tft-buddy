# The planner

How the planner and the highlights behave. The code is `src/planner` and `crates/planner`.

**Principles**

- Works offline, and plans stay on the computer.
- A wrong highlight is worse than a missing one.
- Planning never depends on reading the screen.
- Opens in under 100 ms and answers a key press in under 16 ms.

## Opening it

The gold hex or `Ctrl+H` opens it, and `Ctrl+S` opens it with your board in the game copied in. `Esc`, either shortcut or a click on the game closes it and gives TFT the keyboard back. With TFT closed, it opens from the tray. Both shortcuts can be changed in Settings.

The hex can be dragged anywhere and remembers its spot. Clicking it doesn't take the keyboard from TFT.

## Search

- Exact names first, then prefixes, parts of names, nicknames (`tf`) and traits.
- `1` to `7` filter by cost. `@` finds emblems.
- `Enter` adds the top result to the board and clears the box. `Shift+Enter` keeps the search. A click adds too.
- `Ctrl+Enter` looks it up in Explorer instead: a champion, an item, or a trait at a count (`5 pentakill`). `Ctrl+Shift+Enter` lists everything that matches there. `Enter` does it too when nothing found can go on the board.
- Both are buttons over the results, and `Ctrl` with a click looks up any result.
- Comps that match show under the champions. `Tab` jumps to them.

## Explorer

- `Ctrl+E` opens it. It shows what the ranked boards with everything in its bar have in common: up to six champions, items, components and traits.
- One line can hold several (`kayle ie`), a star (`kayle 3`) and a trait at a count (`6 slayer`). The page answers while you type.
- Click a champion's stars or a trait's count in the bar to change it, or `←` and `→` for the last trait's. A bare number does the same.
- Everything on the page can be clicked to search for it too.
- A comp opens on its board, items and traits. **Copy to planner** makes it a plan.
- `Enter` adds what's lit to the bar. `Ctrl+Enter` adds that champion or emblem to the board instead, or copies the comp. Both are buttons under the suggestions, and `Ctrl` with a click adds any champion or emblem there.
- `Backspace` takes off the last term. `Esc` clears the text, then the open comp, then the terms.

## Board

- New units are placed by role: melee in front, ranged at the back.
- Drag to move or swap. Right-click removes. `Backspace` in an empty search removes the last one.
- `Ctrl+Z` undoes, as far back as you like.
- Plans hold no items and no star levels.
- An emblem adds one to its trait. Copies add up.
- Each champion counts once toward a trait, K/DA included, as in the game's planner.
- Summons appear by themselves when their trait reaches its count, and never count as units.
- Baron takes two team slots.

## Plans

- The open plans are tabs over the board. `＋` or `Ctrl+T` opens an empty one, and the button beside it a copy of the one that's up. `Ctrl+Tab` goes to the next.
- `×` closes a tab. A saved plan stays in Comps; one that isn't is gone, so its `×` asks for a second click.
- Each tab keeps its own undo.
- **Snapshot**, or `Ctrl+S` from the game, replaces it with your board in the game; undo brings it back. A saved plan is left as it is, and the board goes into a new one.
- `Ctrl+Shift+S` saves a copy.
- Naming a plan saves it: the star on its tab, or a double-click on its name. The others last until the match is over.
- Each match starts on one empty board, the other tabs closed. A comp built in the queue is kept for it.
- Plans are in `%APPDATA%\md.zee.tftbuddy\plans.json`, with a backup of the last good copy.
- [Team codes](team-codes.md) can be pasted in and copied out.

## Stats

- **Meta** lists the comps played this patch. Click one for its board, items, emblems and swaps. **Add** makes it a plan.
- Click a champion on the board for its best builds and items. Click items it holds to rank around them.
- An emblem's arrow shows the comps and champions that did best with it.
- Rows rank by how much better they placed, less for few games.

## Highlights

- They follow the plan that's up. Light the flag on a second tab, and both plans are highlighted, whichever is up, until one flag is put out. A third takes the place of one that isn't up.
- With two, the frame stays gold, and the card has a flag in the colour of each plan that wants it. Right-click a tab's flag for another colour.
- A card is framed when its name reads exactly as a champion in the plan, duplicates included, on the first reading that says so.
- A changed card loses its frame before its new name is read. An unchanged one keeps it through missed readings for up to 600 ms.
- A hidden shop clears after 50 ms. If readings stop, everything clears after 250 ms.
- An "Akali" card gets a small `?` when only one of the two Akalis is planned.
- The 2★ box stops a champion's highlights until the next match. Its tick on the board brings them back.
- A click on a box within 250 ms of its card changing is ignored, so a reroll under the cursor ticks nothing.
- Right-click the hex, or use Highlights in the planner, to turn them all off.

## Collab

Set 19 gives Collab to one of 40 groups of champions each match. Hover Collab in the game's trait list and its tooltip settles the group at once. Until then, the traits on the shop's cards and in the panel of each unit you right-click rule groups out until one is left. Once few are left, the Traits tab shows who's in all of them, and dims who's only in some. You can also pick the group there.

Once it's known, the **Collab badge** shows over the match: how boards with 3 Collab placed in ranked games that rolled the group. Point at it for the champions and for 5 Collab. Few boards get that far, so an average counts 20 more boards at 4.5. It hides whenever your shop and level do: on another player's board, in a carousel, during a choice. Drag the badge anywhere, or turn it off in Settings.
