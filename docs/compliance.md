# Working with the game

What TFT Buddy reads, shows and sends. A change to any of it is a decision to make on purpose, not in a code review.

TFT Buddy isn't registered with Riot yet.

## It never touches the game

- **No process access.** It never opens the game's process, reads or writes its memory, injects code or hooks its input or graphics. It finds the game by its window's class and title and its program's name in the system's process list, which opens nothing. On a Mac it uses the system's list of windows.
- **No game files.** It doesn't read or change anything in the game's folder.
- **No input.** It never sends the game a key or a click, and never acts for the player.

Dev builds open the app's own processes to show their CPU, GPU and memory use, and no others. For all programs together they ask the system how busy the processor and the graphics card are, which opens nothing.

## What it reads

Frames of the game's window, through Windows Graphics Capture, or ScreenCaptureKit on a Mac: the ways streaming apps use. Only the game's own window is captured. Frames stay in memory. Between matches, only about one frame a second is looked at, to see the next match begin.

- **The shop:** the five cards' names, and their traits until they have told the match's Collab group.
- **What the player opens:** the champions in a trait's tooltip and the traits in a unit's panel, for the same group. TFT Buddy opens neither itself.
- **The match,** with the [screen reader](reader.md): the round, level, shop and traits, the player's own board and bench, and the player list. Only the player's own board, bench and traits are used, by the plan strip and Snapshot. The rest isn't shown. It can read the timer, XP, gold, streak and the player's augments too, but nothing uses them, so that's off unless a developer turns it on.

Nothing read is uploaded, and none of it goes in the log. Two things are saved: the board a Snapshot copies into a plan, when the player asks for one, and, in `match-in-play`, the game's process id and, with a match under way in it, when its shop was last on screen, so a restart of the app mid-match picks it up again. Dev builds log what they read, and save crops of single parts of the screen on the developer's own machine, and a few seconds of the board where units are hard to follow, to test the reader with.

Units are named by a custom convolutional net, bundled with the app and run on the player's computer.

## What it shows

- **Shop marks**, called Highlights in the app. A frame around each shop card whose champion is in the player's plan. The player can have two plans marked at once, told apart by colour. They follow the shop as it changes. The player picks the champions, before or during the match. The marks rank nothing and suggest nothing, and the app never buys.
- **2★ boxes.** Clicking one stops the marks for that champion for the rest of the match. The click goes to TFT Buddy, not the game, and buys nothing.
- **Collab.** The planner works out the match's Collab group from the traits on the player's shop cards, and from the Collab tooltip and unit panels the player opens.
- **Collab badge.** Once the group is known, a badge over the game shows how boards that ran it placed in finished ranked games, and pointing at it shows the group's champions and the boards that did best with Sona, those with the group's champions first. The group is the same for the whole lobby, and the numbers are the same for everyone in it: nothing of the player's own board, shop or gold goes into them. It can be turned off in Settings.
- **The planner.** It takes the keyboard while it's open, and gives it back when it closes.
- **Stats.** Comps, builds and emblems from finished ranked games, the same for every player and prepared on a server. The player can pick the ranks and regions they come from in Settings or Explorer. They show for what the player opens, searches for or has on the planner's board. Nothing read off the screen picks them by itself, except the match's Collab group: on the Collab badge, and in the list of boards with Sona.
- **Plan strip.** A checklist of the champions the player planned, on up to two boards, lit once they're on the player's own board or bench, with their stars. Clicking one stops the marks for that champion or brings them back, as its 2★ box does. It can be turned off in Settings.
- **Snapshot.** A button and a shortcut that copy the champions on the player's own board into the planner, as the game's own planner does. It also brings the emblems on it, worked out from the counts in the game's trait list, and notes who's on their bench, and everyone's stars, for the routes to Smeech.
- **Routes to Smeech.** A button in the planner that works out which champions would bring the planner's board to the 9 traits that unlock Smeech, as team builders on the web do. It starts from the board in the planner, typed or copied with Snapshot, and the bench of that Snapshot. It answers a press of the button or a change the player makes in the planner, never the game: nothing is read for it, and nothing in it follows the board, the shop or gold as the match goes on. The one thing it takes from the match is the Collab group, once that's known. The player decides what to buy.
- **Boards with Sona.** A button in the planner that lists the boards players most often end on with Sona, from finished ranked games. The match's Collab group, the same for the whole lobby, decides their order; the player's own board, shop and gold don't. The list answers a press of the button, and marks the champions the player had at their last Snapshot.
- **The planner's board** is the player's own input, however it was filled: typed, opened from a comp, or copied with Snapshot. The copy is made when the player asks for one and doesn't follow the game after, and the player could have typed the same board here or in another program. So stats and routes may start from it, and treat every board alike. Under any board of six champions or more, the planner shows how such boards placed in finished ranked games, the items they hold, and how they placed with an emblem, a swap or one more champion.
- **Search.** Averages finished ranked games with the champions, stars, items, traits and final levels the player types or clicks. Nothing read off the screen fills it in. Its lists mark the champions already on the planner's board, and the traits one more would complete there. For a champion searched for, it also says how ranked boards like the planner's placed with that champion added, or in for another.
- **Explorer.** The same finished ranked games as a table, narrowed by the champions, stars, items, traits and final levels the player types or clicks. The champions on the planner's board are there to click, and none counts until the player does. It is the same for every player, and nothing read off the screen changes it.

In dev builds, a **debug panel** shows what the screen reader read, including the player's own augments when reading them is on.

The windows over the game are ordinary windows, not drawn inside it. The shop marks, the Collab badge's card, and the card that counts down to an update, let every click through. The hex, the boxes, the strip and the Collab badge take clicks but never the keyboard.

The planner's shortcuts are registered with the operating system, and only while the game or the planner is in front.

## What it sends

Plain downloads, with nothing about the player in them but the rank and regions picked for the stats, which are in that file's address:

| From | What | When |
| --- | --- | --- |
| `ddragon.leagueoflegends.com` | Champion, trait and item icons | Once each, or again after a request that failed |
| `data.metatft.com` | The game's tooltip text | At start and every six hours, or sooner after a request that failed |
| `tftbuddy-catalog.zee.md` | Set data, stats and ranked boards | At start; stats hourly; both sooner after a request that failed |
| `tftbuddy.zee.md` and GitHub | Updates | At start and every 15 minutes, or 5 after a check that failed |

"Sooner" is after 15 seconds, then twice as long each time it fails again, up to the usual wait, or an hour for what is asked for once.

The stats server can be changed or turned off in Settings. Plans never leave the computer.
