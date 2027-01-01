# Glossary

Terms as TFT Buddy's code uses them.

## The app

- **Button**: the small gold hex floating over the game. A click opens the planner panel without taking the keyboard from TFT; a right-click turns the shop marks on or off.
- **Panel**: the planner over the game: search, its tabs and the hex board.
- **Chord**: a hotkey that opens or closes the panel: `Ctrl+H` by default, or `Ctrl+S` to open it with a snapshot. They are registered only while TFT or the panel is in front.
- **Overlay**: the click-through window over the game that draws the shop marks.
- **Stats pack**: what the catalog server knows from this patch's ranked games, in one file the app keeps on disk (`GET /api/pack`): comps with their boards by level, every champion's finished item builds, and how each emblem placed. Shown only for what the player picks, and not at all with the server off.
- **Tabs**: the four lists beside the board, each about whatever is searched: **Champions**, **Comps** (the saved boards, then the ranked comps), **Items** and **Traits**. While something is searched, **Top** comes before them with the best of each. The open plans over the board are tabs too: **board tabs**.
- **Breakdown**: what the ranked boards say of the board that's up, whoever built it: its average, the best items on each champion, its usual board at each final level, the components it uses, and what would change it: emblems (against boards with none), swaps and who joins (against the board as it is). It counts the boards close to it, with at most two of its champions missing (`crates/link/src/boards/breakdown`).
- **Browsed**: a ranked comp that was opened to look at: it hasn't been changed or saved, nor its flag clicked. The next one browsed takes its tab (`crates/planner/src/tabs.rs`).
- **Explorer**: the panel's other screen: a table of everything on the ranked boards the player's **filters** leave, with how it really placed beside the estimate a search shows (`src/planner/explorer`). Each filter is a term, or **NOT** one, joined to the next by **AND** or **OR**. Its engine (`crates/link/src/boards/explorer`) runs on this PC, on the ranked boards the app downloads with the stats pack. It answers the search too: how the boards with all of the player's **terms** placed, and the comps, champions, items, traits and builds on them.
- **Term**: one thing in the search box: a champion at a star, or at it or better; an item, on one champion or anyone; a component; or a trait at a breakpoint. Always typed or clicked by the player.
- **Final level**: the level a board ended at. Boards that win live longer and level more, so later levels place better whatever they play: a comp at some levels is held against other boards at the same ones (`crates/link/src/boards/explorer/levels.rs`).
- **Depth**: one of a trait's breakpoints, set beside the others in the Traits tab. A board counts for the one it reached, not for those under it.
- **Slam**: an item the components searched for can make.
- **Carrier**: a champion that usually holds items on a comp's boards, with the ones it holds most.
- **Builds**: a champion's best whole builds and single items, in the Items tab. With items held (up to three, clicked by hand, never saved) both rank around them. With three held, it ranks the choices for the third.
- **Delta**: how much better (below 0) or worse a row's boards placed than comparable boards, in placements. Rows rank on the delta plus its noise, so few games never top many.
- **Thin**: a row that rests on under 100 copies. It comes after the ranked rows, dimmed.

## Plans

- **Catalog**: every unit, trait and item of the set the planner knows, built from the set pack.
- **Sample**: whose ranked games the stats count: players, or lobbies, of a rank and above, in a mix of regions, picked in Settings or Explorer (`crates/link/src/sample.rs`). The server has a stats pack for each (`GET /api/packs/<sample>`), and the app leaves the other boards out of the ones it searches. By player, the rank is the board's own player's, so a high one averages better than 4.5, and averages are coloured against the sample's. By lobby, it is the average of the eight, so all their boards count and it averages 4.5; no lobby can be told to be Challenger's. A comp's lineups, the Collab numbers and the finishes are always everyone's, and so are artifacts and radiants, in the regions picked (`crates/link/src/boards/explorer/special.rs`).
- **Catalog server**: where the app gets a newer set pack, the stats pack and the ranked boards. It is TFT Buddy's own unless Settings names another or turns it off.
- **Set pack**: the set data with Riot's ids, names, costs, traits, ranges and icons. It is bundled as `data/setpack.json`, and the catalog server can send a newer one.
- **Game text**: the game's own tooltip text for the set: trait descriptions and tier effects, champion roles and unlock conditions, and what each item gives and does. Bundled as `data/gamedata.json` and refreshed from the live patch.
- **Plan**: a board you are aiming for: units on hexes, plus **+1 traits** for emblems you hold. Plans hold no items. One plan is **active** at a time; when a match is over, those not saved go, but for what was built since its last shop, and an empty one becomes active if none is left; when TFT opens, every one not saved goes. A plan is **saved** once the player names it.
- **Lit**: a plan whose champions the shop marks. The **flag** on its tab is filled. At most two are lit at once.
- **Origin** and **class**: the two kinds of shared trait. An origin is a band or genre (K/DA, Rock); a class is a fighting role (Bodyguard, Slayer). Every unit has an origin or a trait of its own, and most a class. The set pack doesn't say which is which, so the catalog reads the set's lists (`ORIGINS`, `CLASSES`).
- **Emblem**: an item that adds one to its trait. A plan counts the emblems you hold as **+1 traits**.
- **Summon**: a unit a trait puts on the board by itself, such as the Infernal Idol at three Rock. It never counts as a unit.
- **Instrument**: what Beach Pop gives, one at three and a second at five: it stands on a hex, has no health bar and empowers the allies next to it. A plan has it as a summon.
- **Team code**: the game's own Team Planner code. Pasting one loads a plan and copying writes one; it carries champions only ([team-codes.md](team-codes.md)).
- **Training Dummy**: a unit an augment puts on the player's board (Piñata, Armor Stand, Sacrificial Dummy, Dummify; The Tower's is a giant one). The reader knows it, but it's nothing to plan: no team slot, no trait, and Snapshot leaves it out.
- **Snapshot**: the player's board in the game copied over the active plan, or into a new one when that's saved, champions on their hexes. It waits a moment for a board that's changing to stand still. In a fight it copies the last board of the planning phase that stood still, and once the match is over there's none to copy. It brings the board's emblems, and notes the bench and everyone's stars for the routes.
- **Route**: a way from the board that's up to the 9 active traits that unlock Smeech: whom to buy, who comes off the bench and who sits out. *Holding* one opens it as a plan of its own.

## The shop

- **Shop marks**: the frame on each shop card whose champion is in a lit plan. The shop is read up to 60 times a second, and a card is marked only when its name reads exactly. The app's own text calls them **Highlights**.
- **Plan strip**: a checklist of each lit plan, left of the shop until it's dragged elsewhere, beneath the planner when they overlap: each planned champion once, by cost then name, with the stars of the player's best copy on the board or bench, and dark while they have none. One **ticked off** is behind a check, and a click ticks it off or takes the tick back. With two plans lit it has a row for each in its flag's colour, counting the champions the player has. The game-state reader says who that is.
- **Marks switch**: the shop marks on or off, all at once (the floating button's right-click, or **Highlights** in the panel's header). Every planned champion not **ticked off** is marked while it's on.
- **Tick box**: the "☐ 2★" in a marked card's top-right corner. A click **ticks off** its champion (`done` in the code): the shop stops marking it until the next match, or until its tick on the planner's board is clicked.
- **Match state**: what is known of the match being played, each value with when it was last seen so. It's all a feature gets, whichever **source** found it out: today the game-state reader, the only one.
- **Opponents**: the other players in a match as the game-state reader knows them, each by the picture of their name in the player list, so a row is theirs wherever it moves. What the name says is a separate question, and may stay unknown.
- **Scene**: what a captured frame shows, by the game's own signs: planning on your own board, scouting, a fight, a carousel, or a match dimmed by a menu or a choice.
- **Gate**: the first step of the game-state reader. It tells a frame's scene and lets through only the parts worth reading: your board only while planning with nothing over it, the rest of the display in fights too. Whatever it closes keeps its last known value.
- **Spot**: where one of the player's units stands, as guides write it: `A1` (the row nearest the middle of the board, its leftmost hex) to `D7`, or `bench1` to `bench9`.
- **Sight**: naming a unit by its picture. It says a champion, a **stranger** (a unit it can't name) or nothing there, and how near the unit is to each champion it knows. The game state averages a unit's looks and adds who the shop's buys say a unit is; when the two differ the unit has no name unless the **trait list** settles it.
- **Augment strip**: the icons of your augments, over the item bench left of your board, in the order you got them. Some augments share an icon with a stronger version, and the round one was picked in tells them apart.
- **Trait list**: the game's list of your traits and their counts, down the left of the screen. The game-state reader works out from it who the units without a name are: few sets of champions fit the counts beside those already named.
- **Star log**: dev builds' record of which champion each buy starred up, as the shop and board reads work it out, beside what the player ticked off by hand. It changes nothing on screen.
- **Unlockable**: a champion the set locks until a condition is met in the match (Set 19 has 32). The shop never offers it before then. Its **unlock** is the condition as the game text words it, sometimes with a player level. The planner marks it with a padlock and shows the condition in its tooltip.
- **Collab group**: the champions that have Set 19's Collab trait this game, one of 40 fixed groups (`data/collab.json`), plus Sona every game. The trait's tooltip, the shop's cards and the units' panels settle which one; you can pick it by hand in the Traits tab, and it resets with the next match.
- **Finish**: a board many players end on with Sona, whom Collab unlocks at level 10, and the ones that share at least seven more champions with it (`crates/link/src/collab.rs`). The planner lists them under her button, and the Collab badge's card shows the best three for the match's group.
- **Collab badge**: the match's Collab group over the game once it's known: how often ranked boards that got late with it came first or second, and on its card, who's in it and what to end on. The overlay draws the card.
