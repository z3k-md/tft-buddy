# Team codes

TFT Buddy reads and writes the game's own Team Planner code. It carries **champions only** (no
hexes, stars or items), so an imported plan is placed by role, and a copied code drops the plan's
hexes and emblems.

The code is [`crates/planner/src/team_code.rs`](../crates/planner/src/team_code.rs), tested against the vectors
in `crates/planner/tests/fixtures/team_codes.json`. Checked 2026-12-18.

## Format

```
02 43a 432 414 40d 43f 419 42d 447 000 000 TFTSet19
│  └──────────── 10 slots, 3 hex digits each ─────┘ └ set name
└ version
```

- **Version** `02`: two characters. It is what current clients write. Set 13 codes used `01`
  (below).
- **Slots**: exactly 10, each the champion's planner id as 3 hex digits (`0x001`–`0xfff`).
  `000` is an empty slot. Clients write filled slots first and lowercase hex; uppercase hex and
  blanks in any slot still read.
- **Set name**: `TFTSet19` from the live client. The **PBE client writes `None`** instead
  ([tft84-planner #5][tft84], a real client export). Some tools also allow `_Act<n>` after the set
  name, so the reader takes `TFTSet<n>` plus optional `_word` parts.
- **Length** 40 characters for a Set 19 code (36 with `None`).
- **Order**: the slot order is the order the author chose. tactics.tools writes cost then name.
  No source says the game cares about the order on paste.
- **What it holds**: which champions, at most 10, each once. No positions, stars, items, augments,
  Collab group or emblems ([PivotTFT][pivot]: "a team code only holds the champions, not their
  hexes, stars or items"). Baron takes one slot like anyone else. The two Akalis have different
  ids (`3ec` K/DA, `3ea` True Damage), so they never collide.

**Version 01** (old sets): `01` + 10 slots of **2** hex digits + set name, e.g.
`010102030405060708090ATFTSet13`. Its ids were each champion's 1-based position in the set's
champions sorted by `character_id` ([gist][gist]). Version 02 gives each champion an explicit id
instead. TFT Buddy decodes 01 only to say "this code is from Set 13"; it never writes it.

## Where the ids come from

Each champion record carries a `team_planner_code` (decimal; Ahri is 1001 = `3e9`).

- **Sets up to 18: Community Dragon**, [`tftchampions-teamplanner.json`][cd-tp]: one list per
  set name (`TFTSet17`, `TFTSet18`), each entry with `character_id` and `team_planner_code`.
  It is not in `cdragon/tft/en_us.json`.
- **Set 19: MetaTFT**, because Community Dragon has published no Set 19 data: as of
  2026-12-18 its `latest` and `pbe` planner files and `en_us.json` all stop at Set 18 (see also
  [this tracking issue][cd-issue]). MetaTFT's [`TFTSet19_latest_en_us.json`][mtft] has
  `units[].code`, the same id as 3 hex digits (`"code": "3e9"`), keyed by `apiName`, the Riot
  unit id TFT Buddy already stores. All 94 Set 19 units in the crawl data match an `apiName` exactly
  (`DA_19_Ahri`, `DA_Kaisa19`), each has a code, and the 94 codes are distinct. The live and PBE
  files (releases 19.2 and 19.3) agree on every unit. Match ids exactly, not by other sites'
  spelling: tactics.tools writes `DA_KaiSa19`.

Set 19 ids run `0x3e9`–`0x44f`. **Ids are reused across sets**: Set 18 also starts Ahri at 1001.
So a code is only read against the set its suffix names.

Two traps in the data:

- **Non-shop forms share ids.** `TFT19_Elise` has `3fd` like `DA_Elise19`, and `TFT19_Chogath`
  has `3f9`. Build the table from the catalog's 94 shop units only.
- **Ids moved once on PBE.** An earlier MetaTFT snapshot gave Graves, Nasus and Mordekaiser all
  `449` ([tft84-planner #5][tft84]); now they are `449`, `44a`, `44b`. Rebuild the table every
  patch and fail the build if two units share an id or a unit has none.

## Set 19 test vectors

All in the fixture, with their sources. The unit table there is the 94 Set 19 units with their
names, costs and planner ids.

| Code | Units | Source | How checked |
|---|---|---|---|
| `0243a43241440d43f41942d447000000None` | Vladimir, Thresh, Locke, Kayle, Yorick, Mel, Swain, Olaf | [tft84-planner #5][tft84] | A PBE client export; the unit list is the source's own |
| `0243f4434383f43fb41e412400407000TFTSet19` | Yorick, Zeri, Vi, Bard, Dr. Mundo, Nunu & Willump, Leona, Galio, Jax | [YouTube, "Zeri Exodia"][yt] | The title names Zeri; the code sits inside description text |
| `0240f4034213fc3fe4113e93ee3f3449TFTSet19` | Kennen, Gragas, Qiyana, Ekko, Evelynn, K'Sante, Ahri, Alune, Aurora, Graves | [tactics.tools][tt] | Every unit is in that comp's own unit list |
| `0240f41340744a4273f44113ed412438TFTSet19` | Kennen, Lillia, Jax, Nasus, Seraphine, Bard, K'Sante, Alistar, Leona, Vi | [tactics.tools][tt] | Same |
| `024474034053f63fa40a42d3ed437435TFTSet19` | Olaf, Gragas, Illaoi, Braum, Draven, Kai'Sa, Swain, Alistar, Vayne, Twisted Fate | [tactics.tools][tt] | Same |
| `0240244743042543944943743f441420TFTSet19` | Gnar, Olaf, Taric, Samira, Viego, Graves, Vayne, Yorick, Yuumi, Pyke | [tactics.tools][tt] | Same |
| `024054154004113ee43b43c43e441406TFTSet19` | Illaoi, Lucian, Galio, K'Sante, Alune, Wukong, Xayah, Yone, Yuumi, Janna | [tactics.tools][tt] | Same |

Also in the fixture: a Set 18 code checked against Community Dragon (must be refused), two v1
Set 13 codes (decoded, then refused), synthetic edge cases (blank middle slots, uppercase,
whitespace, an unknown id), codes that must not parse, and plans that must not encode.

The fixture has `decode` (text to units), `decode_raw` (text to version, set and ids), `encode`
(units to the exact code, and back), `import` (expected errors or partial loads),
`encode_refused` and `invalid`.

**Still to check against the live client:** paste a code TFT Buddy wrote into the live
client's Team Planner, and paste the client's own copy into TFT Buddy. The format is confirmed
by a real client export and by codes that sites publish for players to paste, but not yet by
us.

## How TFT Buddy uses it

**Import** (paste in the panel):

1. Find a code anywhere in the pasted text, so "Team code: 02…TFTSet19" works.
2. Refuse a code for another set ("This code is for Set 18"). Accept `None`, the PBE client's
   suffix, as the current set.
3. Map ids to catalog units in slot order, skipping repeats. An id the catalog doesn't know is
   skipped, and the plan says so ("1 champion in the code isn't in Set 19"). Only refuse when no
   unit is known.
4. Make a new plan (or replace the open one, with undo) with no unit on a hex yet,
   then place them: front line first by role and range, carries in the back corners.
   Name it "Imported", then "Imported 2" and so on; the user renames it.

**Export** (a "Copy code" button and key):

1. Units in plan order, each once. Hexes and emblems are dropped.
2. More than 10 units, or a unit with no planner id: don't write a code, and say why. Never drop a
   unit silently.
3. Always write `02`, lowercase hex and the catalog's set name (`TFTSet19`), never `None`.

Copying and pasting go through the clipboard only, and the user pastes into the game. TFT Buddy
never types into the game ([compliance.md](compliance.md)).

**Catalog.** `SetPackUnit::planner_id` has each unit's id in codes. The set name is `"TFTSet" + set`.
A unit without an id can't be exported.

## Sources

- [gist]: bangingheads, "TFT Team Planner Codes" (version 01, ids, blank slots):
  https://gist.github.com/bangingheads/243e396f78be1a4d49dc0577abf57a0b
- [cd-tp]: Community Dragon planner ids:
  https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/tftchampions-teamplanner.json
- [mtft]: MetaTFT Set 19 lookup (`units[].code`):
  https://data.metatft.com/lookups/TFTSet19_latest_en_us.json
- [tft84]: tft84-planner PR #5, a real PBE client export and the `449` collision:
  https://github.com/ericchen1121/tft84-planner/pull/5
- [tt]: tactics.tools comps, codes in the page data (`groups[].full.code`):
  https://tactics.tools/team-compositions
- [yt]: "TFT Set 19 PBE - Zeri Exodia": https://www.youtube.com/watch?v=hrdMJN5yLf0
- [pivot]: PivotTFT, "TFT Team Builder and Team Codes":
  https://www.pivottft.com/guides/tft-team-planner-guide/
- [cd-issue]: "Switch … Set 19 back to Community Dragon once it publishes TFTSet19":
  https://github.com/DanielH2018/server/issues/10869
- Other implementations that agree on version 02: xhw994/tft-sandbox
  (`src/logic/team-planner-code.js`), dungnt1312/TftCoaching
  (`crates/tft-core/src/riot_team_planner_code.rs`, a Rust encoder and decoder with tests),
  rufflehuffle/tftrolldown (`js/planner.js`, versions 01 and 02), kingsley1996/meta-board-tft,
  JSGamingggg/Tactician-s-Forge, all on GitHub.

[gist]: https://gist.github.com/bangingheads/243e396f78be1a4d49dc0577abf57a0b
[cd-tp]: https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/tftchampions-teamplanner.json
[mtft]: https://data.metatft.com/lookups/TFTSet19_latest_en_us.json
[tft84]: https://github.com/ericchen1121/tft84-planner/pull/5
[tt]: https://tactics.tools/team-compositions
[yt]: https://www.youtube.com/watch?v=hrdMJN5yLf0
[pivot]: https://www.pivottft.com/guides/tft-team-planner-guide/
[cd-issue]: https://github.com/DanielH2018/server/issues/10869
