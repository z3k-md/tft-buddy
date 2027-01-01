# The planner

How the planner and the shop marks behave. The code is `src/planner` and `crates/planner`.

**Principles**

- Works offline, and plans stay on the computer.
- A wrong mark is worse than a missing one.
- Planning never depends on reading the screen.
- Opens in under 100 ms and answers a key press in under 16 ms.

## Opening it

The gold hex or `Ctrl+H` opens it, and `Ctrl+S` opens it with your board in the game copied in. `Esc`, either shortcut or a click on the game closes it and gives TFT the keyboard back. With TFT closed, it opens from the tray. Both shortcuts can be changed in Settings.

The hex can be dragged anywhere and remembers its spot. Clicking it doesn't take the keyboard from TFT.

## Search

One box searches for everything, and the tabs under it show what's known of it: **Champions**, **Comps**, **Items** and **Traits**. The tabs answer while you type.

- While something is searched, a **Top** tab comes first with the best of the others: what a champion would change on your board, up to three comps, then a champion's builds, items and emblems, who holds an item, a trait's champions, or what components make. Clear the search and it goes, back to the tab you were on.
- **On your board** is for a champion you don't have there: the best ones to put it in for, then adding it as one more. The change in placement is against ranked boards with the board as it is, at the same final level with as many items. They needn't be exactly your board, only have the rest of it. A click makes the change and `Ctrl+Z` takes it back. It's the same for any board, a Snapshot too. A change seen on fewer than 25 boards is left out.
- The start of a comp's name (`jazz jinx`) finds the comp. `Enter` or a click opens it.

- Names, parts of names, nicknames (`tf`, `ie`) and initials, with a typo or two forgiven. `@` finds emblems alone.
- One line can hold several things (`kayle ie`), a star (`kayle 3`) and a trait at a count (`6 slayer`).
- `Enter` adds the lit champion or emblem to the board and clears the box. `Shift+Enter` or a click keeps the text. `↑` and `↓` light another match.
- `Tab`, `Ctrl+Enter` or a `Ctrl` click keeps the match as a term instead, up to six. `Enter` does too for one that doesn't go on the board.
- With terms, every tab is about the ranked games that had all of them. Click a champion's stars or a trait's count to change it. A bare number changes the last trait's.
- The `+` after a champion's stars is "or better"; click it for that star alone.
- An item searched for after a champion is on that champion, whose face its chip shows. Click the face for the item on anyone.
- **Final level** says how those games placed by the level they ended at, and by the last champion's stars. Click a level, a star or a cell and everything under it counts only those games. Under **Top** it shows once a level is picked. Levels side by side add up: `≤7` and `8` are the games that never reached 9. They stay picked while the search changes.
- Click a champion on the board to search for its items, or a trait beside the board for its champions.
- `←` and `→` change tabs while the box is empty.
- `Backspace` in an empty box takes off the last term, then the last champion. `Esc` clears the text, then the terms and levels, then closes the planner.

## Explorer

**Explorer**, beside the search box, puts a table of everything on the ranked boards in place of the board, to narrow down and sort. What's searched for comes along as its filters, components as what they make, and **Board** or `Esc` goes back.

- What's typed becomes a filter. A game counts when every filter holds. `Enter`, `Tab` or a click adds the lit match, and `Backspace` in an empty box takes the last one off. There can be 16.
- The filters are a chain, each joined to the next by **AND**. A click on it makes it **OR**, and puts the two in one bracket: Kayle, and Smeech or Rakan. Drag a card to another place to join it to something else.
- **NOT** on a card, or a click on its picture, turns it round: only the games without it. The chain then has a **NOT** before the card, and a click on that turns it back.
- A champion is at 2★ and no other star, unless one is typed or clicked. **NOT** a champion is at any star.
- `+` on a champion's card adds an item they hold, up to three. A click on the item makes it one they don't hold, and `×` clears it, so that it can go either way. Typed after a champion, an item goes on their card.
- An item typed alone is on anyone, and its card is only its name. **Champions** is then who should hold it, an emblem too: each one's finished builds with it against those without, best gain first. Comp, level, star and the items it's usually held with are evened out, so a champion who places well anyway gets no credit for that. **Held** is the share of a champion's builds that have it: under 4% for a craftable item, they aren't listed. Nor are those with under 30 such builds, unless picked. **With** puts it on that champion. With two such items, it's who holds both. **Without**, on an item's row, is how to leave one out.
- A trait is at exactly its breakpoint: 3 isn't 5.
- **Final level** counts only the games that ended there, as in the search.
- **Your board** has the planner's champions. Click one to filter by it, or **Filter by all**. Nothing of the board counts until then.
- **Champions**, **Items**, **Traits** and **Comps** list everything there is, 7-costs too. Champions are at 2★, and **By star** lists them at each, unless an item is on anyone. **Other**, under Comps, is the boards of no known comp. Items are the ones on a champion filtered by, or on anyone.
- Click a heading to sort by it, and again to turn it round. Comps start by average and the rest by Delta, and each keeps its own.
- **Avg**, **Top 4** and **Win** are how those games really placed. **Adjusted** is the average a search shows: against boards of the same comp at the same final level with as many items, moved towards what's usual when there are few games. So a champion only winning boards can afford gets no credit for that. **Delta** is Adjusted against that of all the games the filters leave: what adding the row does, and what **With** then shows.
- Rows on few games are left out, and the foot of the table says how many more a lower choice would list. The fewest to be listed can be picked.
- On a row, **With** and **Without** make it a filter, `＋` puts it on the board and `✓` takes it off. **Open** opens a comp in a tab, as a click on it does under Comps.
- The ranks and regions are the ones in Settings, and changing them in either place changes both.

## Comps

- Your saved boards come first, then the ranked comps. A search narrows both.
- A click opens one in a tab. `↓` goes on from the matches into the comps, and `Enter` opens the one it's on. Your own board keeps its tab.
- A ranked comp you only look at has its name in italics, and the next one takes its tab. It stays once you change it, save it or click its flag.
- With no search, a final level ranks the comps by the games that ended there, coloured against all games that did.
- One that a plan already has opens that plan.
- Champions already on your board are underlined, and ones searched for are ringed.

## Champions, items and traits

- With nothing searched, **Champions** is the whole roster, by cost. Otherwise it lists who goes with the search, and who carries.
- The traits beside a champion light up with the count it would bring them to on your board.
- For a champion, **Items** has its best builds and what each item does for it. Click items it holds to rank the rest around them; a right-click lets go of one.
- **Artifacts** and **Radiants** beside its items switch to those found on at least 50 of its builds, against its usual build. They count games of every rank, whichever Settings has, since few games offer one. With items held, the radiants are only what those can be made into. A new search is back on **Craftable**.
- Search for an artifact or a radiant and **Best on** has the champions it does most for, each against its own usual build. With under 50 builds on anyone, **Held by** has who holds it most.
- For components, **Items** has what they make. A `Ctrl` click on an emblem there adds it to the board.
- **Traits** has your board's traits and Collab, and for a trait searched, how each of its counts placed.
- Rows rank by how much better they placed, less for few games.
- Point at any item for its tooltip: the game's stats and text, its recipe, and the champions who hold it most, each with how it changes their placement. Artifacts and radiants have the champions they do most for, as in Explorer.

## Board

- New units are placed by role: melee in front, ranged at the back.
- A whole team, from a comp or a team code, is placed together: the main tanks at the ends of the front row, the best melee carry in the second and the ranged carries in the back corners. Who matters most goes by the items ranked boards give them, or by cost without those.
- Drag to move or swap. Right-click removes.
- `Ctrl+Z` undoes, up to 100 changes back.
- Plans hold no items and no star levels. The items on the board are what its champions do best with.
- An emblem adds one to its trait. Copies add up.
- Each champion counts once toward a trait, as in the game's planner. K/DA counts its champions' stars, once a Snapshot has read them.
- Summons appear by themselves when their trait reaches its count, and never count as units.
- Baron takes two team slots.

## How a board places

From six champions on, the planner says how the board that's up did in ranked games, whether it's a comp, your own or a Snapshot. A board hardly anyone plays shows nothing.

- Over the board are its average and games. They're of games with exactly that board and its emblems. With under 25 of those they're of boards that size with a champion or two changed, marked `≈`.
- Champions who usually hold items show their best build, and the strip under the board has the components such a board uses, most first.
- **Final level** says how it and boards close to it placed by the level they ended at. Click one for the board played most there.
- **Emblems**, the next unit and **Swaps** have how such boards placed with the change made, best first. A click makes it.
- Every click is a change to the board, so `Ctrl+Z` takes it back.
- The lists for Smeech and Sona take its place while they're open.

## Plans

- The open plans are tabs over the board, up to five. `＋` or `Ctrl+T` opens an empty one, unless the one that's up is empty already: then there's no `＋`. `Ctrl+Tab` goes to the next. When they don't all fit, the wheel scrolls them.
- `×` or a middle click closes a tab. A saved plan stays under Comps. One that isn't saved is gone, and so is a saved one that was cleared, so their `×` turns into **Close?** and waits for a second click. A comp you only looked at closes at once.
- Each tab keeps its own undo. A saved plan that was cleared stays until its tab closes, so undo can bring it back.
- **Snapshot**, or `Ctrl+S` from the game, replaces it with your board in the game; undo brings it back. It brings your emblems, worked out from the game's trait list, and says so when they couldn't be read. It notes who's on your bench too, for the [routes to Smeech](#smeech). A saved plan is left as it is, and the board goes into a new one.
- A right-click on a tab, or the `▾` on the one that's up once it has a champion or an emblem, saves or renames its board, duplicates it, or copies its team code.
- `Ctrl+Shift+S` saves a copy.
- Naming a plan saves it: **Save** under its tab's `▾`, or a double-click on the tab. The others go when the match is over. A crash and a reconnect within 75 seconds is the same match.
- Each match starts on one empty board, the other tabs closed but for a saved plan that was cleared. A comp built or opened in the queue is kept for it, from the last match's last shop on, with TFT or TFT Buddy closed in between too, and a blank board left up beside it closes as the match loads, unless the planner is open.
- Plans are in `%APPDATA%\md.zee.tftbuddy\plans.json`, with a backup of the last good copy. When a new set is out they're deleted.
- [Team codes](team-codes.md) can be pasted in and copied out.

## Smeech

Smeech unlocks at level 9 with 9 active traits, unique ones aside. His button under the board counts the board's, and pressing it lists the shortest routes to 9: whom to buy, who comes off the bench, who sits out for the round, and the traits that brings.

- They start from the board that's up, its emblems, and the bench of the last Snapshot. The game isn't read again until the next one.
- Champions on the board you didn't have at that Snapshot are listed as **Not owned**. They aren't among a route's buys.
- Fewest buys come first, then fewest champions sitting out, then the ones a level 8 shop offers soonest. Up to three share the fewest buys. Past four buys there's no short route.
- Buy everyone before the "and", then one of those joined by "or": they fill the same place.
- Point at a route to see it on the board. Click a champion who'd sit out to keep them on, such as one who wears an emblem: the planner doesn't know who does.
- **Team** adds the slots an augment or item gives you. A Snapshot of a bigger team sets it.
- **Hold** opens the route in a tab of its own and lights both it and the board you came from.
- Champions who have to be unlocked themselves are never among the buys. Collab counts once its group is known, and a line says when it isn't.

## Sona

Sona unlocks at level 10 once Collab has inspired its champions 20 times, so Collab has to be on for a while first. Most players then drop it and keep her. Her button under the board counts the board's Collab, and pressing it lists the boards that end with her most often, from ranked games.

- The same few boards win in every match, whatever the Collab group. Those with two of this match's Collab champions come first, then those with one, each by how often they came first or second.
- This match's Collab champions are ringed. The ones you had at the last Snapshot are underlined, or without one, those on the board that's up.
- **Until Sona** is how many more Collab champions to play beside that board until she's unlocked, and who they can be.
- Point at a board to see it above. **Hold** opens it in a tab of its own and lights both it and the board you came from.
- A board counts games that ended on it, or on one that shares at least seven champions with it besides Sona. The server lists those with at least 40.

## Shop marks

A mark is the frame around a shop card whose champion is in a lit plan. The planner's switch for them is called **Highlights**.

- A tab's flag says whether its plan is lit, whichever tab is up. Click it to change it. At most two are lit: a third takes the place of one that isn't up. None may be.
- A new tab starts lit, unless two are already.
- Each tab's flag has a colour of its own, which it keeps until it closes: green, blue, red, purple and orange, the first one free. It's filled while the plan is lit.
- With two, a card's frame and 2★ box have the colour of the plan that wants it. One both want is framed half in each. The plan strip has a row for each, in its colour, with how many of its champions you have.
- A card is marked when its name reads exactly as a champion in the plan, duplicates included, on the first reading that says so.
- A changed card loses its mark before its new name is read. An unchanged one keeps it through missed readings for up to 600 ms.
- A hidden shop clears after 50 ms. If readings stop, everything clears after 250 ms.
- An "Akali" card's 2★ box has a `?` when only one of the two Akalis is planned.
- A click on the 2★ box ticks its champion off: the shop stops marking it until the next match. A click on its tick on the board takes that back.
- On the plan strip a champion ticked off is behind a check. A click on one there ticks it off or takes the tick back, to go for 3★ say. A press that moves drags the strip instead.
- A click on a box within 250 ms of its card changing is ignored, so a reroll under the cursor ticks nothing.
- Right-click the hex, or use **Highlights** in the planner, to turn the marks off, the plan strip too. Turned on again, the same plans are lit; if none was lit, the plan that's up is.
- While they're off, a click on a flag turns them on for that plan alone.

## Collab

Set 19 gives Collab to one of 40 groups of champions each match. Hover Collab in the game's trait list and its tooltip settles the group at once. Until then, the traits on the shop's cards and in the panel of each unit you right-click rule groups out until one is left. Once few are left, the Traits tab shows who's in all of them, and dims who's only in some. You can also pick the group there.

Once it's known, the **Collab badge** shows over the match: how many of the boards that ended at level 9 or above with Collab on, or with Sona, came first or second in ranked games that rolled the group. Point at it for the champions, every placement, the other level 9 boards of the same games, and the three best [boards with Sona](#sona) for the group. Some groups are seldom played, so 20 more boards that placed as the others did are counted in. It hides whenever your shop and level do: on another player's board, in a carousel, during a choice. Drag the badge anywhere, or turn it off in Settings.
