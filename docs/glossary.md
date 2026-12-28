# Glossary

Terms as TFT Buddy's code uses them.

## The app

- **Button**: the small round button floating over the game. A click opens the planner panel without taking the keyboard from TFT; a right-click turns shop marks on or off.
- **Panel**: the planner over the game: search, the hex board, traits and the plan list.
- **Chord**: a hotkey that opens the panel, on the plan (`Ctrl+H` by default) or on the player's own board (`Ctrl+S`). They are registered only while TFT or the panel is in front.
- **Overlay**: the click-through window over the game that draws the shop marks.
- **Stats pack**: what the catalog server knows from this patch's ranked games, in one file the app keeps on disk (`GET /api/pack`): comps with their boards by level, every champion's finished item builds, and how each emblem placed. Shown only for what the player picks, and not at all with the server off.
- **Comps**: the full-panel library. **My Comps** holds this game's plans and the saved ones. **Meta** lists the stats pack's comps when available. **Add** makes a comp's most played board a new plan.
- **Opened comp**: a Meta comp unfolded to its board, with the best items on each champion and its **picks**: emblems (against its boards with none), swaps (against the board as it was) and who joins at the next team size (against the others who do). Every delta stays inside the comp, at the same final level and number of items (`crates/link/src/boards/comp.rs`).
- **Explorer**: the strongest comps for what the player says they have. It compares each comp's ranked boards holding all of it with the comp's other boards, at the same final level and number of items. It searches the ranked boards the app downloads with the stats pack, on this PC.
- **Holding**: in Explorer, what the player has: finished items, loose components, emblems (the active plan's to begin with) and champions the comp must field. Always picked by hand.
- **Expected**: in Explorer, a comp's average placement moved by what the held items add to it, less the noisier that is. Comps rank on it.
- **Fit**: in Explorer, the share of a comp's ranked boards that hold everything held. A comp is listed from 10%, or from a third of the best comp's fit when few boards hold it at all.
- **Next item**: in Explorer, an item that finishes the build of the champion usually holding the held ones. Its delta compares finished builds with it against those with something else, and its percentage is how many have it.
- **Item strip**: the item builds under the board for the champion clicked on it. It ranks whole builds and single items; with items held (up to three, clicked by hand, never saved) both rank around them. With three held, it ranks the choices for the third.
- **Delta**: how much better (below 0) or worse a row's boards placed than comparable boards, in placements. Rows rank on the delta plus its noise, so few games never top many.
- **Thin**: a row that rests on under 100 copies. It comes after the ranked rows, dimmed.

## Plans

- **Catalog**: every unit, trait and item of the set the planner knows, built from the set pack.
- **Catalog server**: where the app gets a newer set pack, the stats pack and the ranked boards. It is TFT Buddy's own unless Settings names another or turns it off.
- **Set pack**: the set data with Riot's ids, names, costs, traits, ranges and icons. It is bundled as `data/setpack.json`, and the catalog server can send a newer one.
- **Game text**: the game's own tooltip text for the set: trait descriptions and tier effects, champion roles and unlock conditions. Bundled as `data/gamedata.json` and refreshed from the live patch.
- **Plan**: a board you are aiming for: units on hexes, plus **+1 traits** for emblems you hold. Plans hold no items. One plan is **active** at a time, the one on screen, and one is **followed**, the one the shop marks and the plan strip go by: the same plan, but while the player looks at a snapshot. When a match is over, or TFT opens, an empty one takes over and those not saved go. A plan is **saved** once the player names it.
- **Origin** and **class**: the two kinds of shared trait. An origin is a band or genre (K/DA, Rock); a class is a fighting role (Bodyguard, Slayer). Every unit has an origin or a trait of its own, and most a class. The set pack doesn't say which is which, so the catalog reads the set's lists (`ORIGINS`, `CLASSES`).
- **Emblem**: an item that adds one to its trait. A plan counts the emblems you hold as **+1 traits**.
- **Summon**: a unit a trait puts on the board by itself, such as the Infernal Idol at three Rock. It never counts as a unit.
- **Instrument**: what Beach Pop gives, one at three and a second at five: it stands on a hex, has no health bar and empowers the allies next to it. A plan has it as a summon.
- **Team code**: the game's own Team Planner code. Pasting one loads a plan and copying writes one; it carries champions only ([team-codes.md](team-codes.md)).
- **Training Dummy**: a unit an augment puts on the player's board (Piñata, Armor Stand, Sacrificial Dummy, Dummify; The Tower's is a giant one). The reader knows it, but it's nothing to plan: no team slot, no trait, and Snapshot leaves it out.
- **Snapshot**: the player's board in the game copied into the plan "My board", champions on their hexes, to look at beside the plan followed. It waits a moment for a board that's changing to stand still. In a fight it copies the last board of the planning phase that stood still, and once the match is over there's none to copy.

## The shop

- **Shop marks**: the frame and flag on each shop card whose champion is in the plan, read up to 60 times a second. A card is marked only on an exact name read.
- **Plan strip**: a checklist of the plan, left of the shop until it's dragged elsewhere, while the planner is closed: each planned champion once, by cost then name, with the stars of the player's best copy on the board or bench, and dark while they have none. The game-state reader says who the player has.
- **Marks switch**: the shop marks on or off, all at once (the floating button's right-click or the switch in the panel header). Every planned champion not **ticked off** is marked while it's on.
- **Tick box**: the "☐ 2★" in a marked card's top-right corner. A click **ticks off** its champion: the shop stops marking it until the next match, or until its tick on the planner's board is clicked.
- **Match state**: what is known of the match being played, each value with when it was last seen so. It's all a feature gets, whichever **source** found it out: today the game-state reader, the only one.
- **Roster**: the other players in a match as the game-state reader knows them, each by the picture of their name in the player list, so a row is theirs wherever it moves. What the name says is a separate question, and may stay unknown.
- **Scene**: what a captured frame shows, by the game's own signs: planning on your own board, scouting, a fight, a carousel, or a match dimmed by a menu or a choice.
- **Gate**: the first step of the game-state reader. It tells a frame's scene and lets through only the parts worth reading: your board only while planning with nothing over it, the rest of the display in fights too. Whatever it closes keeps its last known value.
- **Spot**: where one of the player's units stands, as guides write it: `A1` (the row nearest the middle of the board, its leftmost hex) to `D7`, or `bench1` to `bench9`.
- **Sight**: naming a unit by its picture. It says a champion, a **stranger** (a unit it can't name) or nothing there, and how near the unit is to each champion it was taught. The game state averages a unit's looks and adds who the shop's buys say a unit is; when the two differ the unit has no name unless the **trait list** settles it.
- **Augment strip**: the icons of your augments, over the item bench left of your board, in the order you got them. Some augments share an icon with a stronger version, and the round one was picked in tells them apart.
- **Trait list**: the game's list of your traits and their counts, down the left of the screen. The game-state reader works out from it who the units without a name are: few sets of champions fit the counts beside those already named.
- **Star log**: dev builds' record of which champion each buy starred up, as the shop and board reads work it out, beside what the player ticked off by hand. It changes nothing on screen.
- **Unlockable**: a champion the set locks until a condition is met in the match (Set 19 has 32). The shop never offers it before then. Its **unlock** is the condition as the game text words it, sometimes with a player level. The planner marks it with a padlock and shows the condition in its tooltip.
- **Collab group**: the champions that have Set 19's Collab trait this game, one of 40 fixed groups (`data/collab.json`), plus Sona every game. The trait's tooltip, the shop's cards and the units' panels settle which one; you can pick it by hand in the Traits tab, and it resets with the next match.
