// What crosses between Rust and the UI. Written by src-tauri/src/contract.rs: change the Rust, then run
// `BLESS=1 cargo test -p tft-buddy contract`.
//
// The JSON is snake_case, enums with data are tagged with `kind`, and `None` is `null`. The Rust says
// more: what each variant of an enum means, and what the constants are for.

/** Every command, with what it takes and answers. */
export interface Commands {
  /** The icon of each unit, trait and item of the set pack in use (a cached file or its URL). Asked again after each `art` event. */
  art_manifest(): ArtManifest;
  /** The badge as it is now, for a window that just loaded. */
  collab_badge(): CollabBadge | null;
  /** The pointer is over the badge, or has left it. */
  collab_card(args: { on: boolean }): void;
  /**
   * Collapses the debug panel to its header, or opens it again, and saves it. The reader's next
   * state resizes the window and tells its page.
   */
  debug_collapse(args: { on: boolean }): void;
  get_settings(): Settings;
  get_status(): Status;
  /** From the panel's page, in dev builds. */
  panel_changed(): void;
  /** Takes a window's timings. */
  perf_ui(args: { spans: Array<UiSpan> }): void;
  /** Where each of these teams would stand as a new board, by its place in the list. */
  planner_arrange(args: { teams: Array<Array<string>> }): Array<Array<Hex | null>>;
  /** The board Snapshot would copy. */
  planner_board(): BoardSeen;
  planner_catalog(): Catalog;
  /** Settings started or stopped recording a chord. */
  planner_chord_recording(args: { on: boolean }): void;
  /** Hides the panel and gives TFT the focus back. */
  planner_close(): void;
  /** This game's Collab group as far as the game has shown it; `None` when the set has no known groups. */
  planner_collab(): CollabStatus | null;
  /** The status after the pick. */
  planner_collab_pick(args: { args: CollabPickArgs }): CollabStatus | null;
  /** The unit ids ticked off this match, sorted: the shop has stopped marking them. */
  planner_done(): Array<string>;
  /** Rejects with an [`EditError`]; nothing changed then. */
  planner_edit(args: { args: PlannerEditArgs }): EditOutcome;
  planner_gamedata(): GameData | null;
  /** A double-click on the panel's header: forget where it was dragged and put it back over the board. */
  planner_reset_spot(): void;
  /** Ticks a champion off, or takes the tick back; the same list after it. */
  planner_set_done(args: { args: DoneArgs }): Array<string>;
  /**
   * Copies the board over the active plan, or into a new one when that's saved. Rejects with an
   * [`EditError`].
   */
  planner_snapshot(): SnapshotOutcome;
  planner_state(): PlanState;
  /** The floating button was clicked: open the panel, or close it. */
  planner_toggle(): void;
  /** Exits the app (the tray's Exit and the Settings page). */
  quit(): void;
  set_settings(args: { settings: Settings }): Settings;
  /**
   * Turns the shop marks on or off (the floating button's right-click, the switch and the flags in
   * the panel), saves it, and tells every window at once. Off trumps the boards' flags, which keep
   * what they were; on with none lit lights the board that's up. Returns the setting as saved.
   */
  set_shop_marks(args: { on: boolean }): boolean;
  /**
   * How the board in the planner placed in past ranked games, the best items on it and what would change
   * it; `None` when hardly anyone plays it.
   */
  stats_breakdown(args: { unit_ids: Array<string>; bonus_traits: Array<string> }): Breakdown | null;
  /** The builds for one unit, holding `holding` (completed item ids); `None` with no pack. */
  stats_builds(args: { unit_id: string; holding: Array<string> }): Builds | null;
  /** Every comp's numbers with an emblem on the board, and without. */
  stats_emblem_split(): Array<EmblemSplit>;
  /**
   * Everything about the past ranked boards with all the player typed, at the final levels picked
   * (`None` for all).
   */
  stats_explore(args: { terms: Array<Term>; levels: Levels | null }): Explored;
  /**
   * The boards to end on with Sona, the best for the match's Collab group first; `unit_ids` is empty
   * while it isn't known.
   */
  stats_finishes(args: { unit_ids: Array<string> }): Array<Finish>;
  /**
   * What a champion would change on the board in the planner, by the past ranked boards that ended at
   * `levels`.
   */
  stats_fit(args: { team: Array<string>; unit_id: string; levels: Levels | null }): Fit;
  stats_overview(): StatsOverview;
  /**
   * Everything on the past ranked boards the player's filters leave, at the final levels picked, for
   * Explorer to list.
   */
  stats_table(args: { filters: Array<Filter>; levels: Levels | null }): Table;
  /** The player presses the grip: [`strip_resize`] goes by the size it has now. */
  strip_grip(): void;
  /**
   * The player drags the grip: `by` is the size wanted against the size it had when that was
   * pressed. The top-left corner stays put unless the strip would leave the game. The size and the
   * spot are remembered (and saved once the drag settles).
   */
  strip_resize(args: { by: number }): void;
  /** Checks for an update now, and downloads it. Returns the version that is ready to install. */
  update_check(): string | null;
  /** Installs the downloaded update now, whether or not a game is on. */
  update_install(): void;
}

/** Every event, with what it carries. */
export interface Events {
  /** Once a second, and at once when a setting changes. */
  status: Status;
  /** Newer icons are on disk: ask for the manifest again. */
  art: null;
  /** Newer game text is in use: ask again. */
  gamedata: null;
  /** The stats' overview changed: ask again. */
  stats: null;
  /** After any change: edits, and `dirty` or `error` changing. */
  'planner://state': PlanState;
  /** To the overlay when they change, now and then while they don't, and on a watchdog clear. */
  'planner://marks': SentMarks;
  /**
   * When what the game has shown of its Collab group or the player's pick changes, and when a new
   * game starts.
   */
  'planner://collab': CollabStatus;
  /** The champions ticked off, when they change, a new match's empty list included. */
  'planner://done': Array<string>;
  /**
   * When the board Snapshot would copy gains or loses a unit, and when it's forgotten as its match
   * is over.
   */
  'planner://board': BoardSeen;
  /** To the plan strip when it changes or hides, and now and then while it shows. */
  'planner://strip': PlanStrip;
  /** To the panel each time it opens, so it focuses and selects its search box. */
  'planner://opened': null;
  /** To the panel when the board chord opens it, so it takes a snapshot. */
  'planner://snapshot': null;
  /** To the panel, after `planner://opened`: show Settings. */
  'panel://settings': null;
  /** The boxes to draw, to the ticks window. */
  'ticks://boxes': Array<TickBox>;
  /** To the badge's own window; null while the match's group isn't known. */
  'collab://badge': CollabBadge | null;
  /** The card to draw over the game, or null, to the overlay. */
  'collab://card': CollabCard | null;
  /** To the update card, while it counts down. */
  'update://countdown': Countdown;
  /** To dev builds' debug panel. */
  'gamestate://state': StatePayload;
  /**
   * `true` every window of the performance log, for what was timed since the last; `false` when the
   * log closes.
   */
  'perf://beat': boolean;
}

export const BOARD_ROWS = 4 as const;
export const BOARD_COLS = 7 as const;
export const FRONT_FILL = [3, 2, 4, 1, 5, 0, 6] as const;
export const BACK_FILL = [0, 6, 1, 5, 2, 4, 3] as const;
export const MAX_COPIES = 2 as const;
export const MAX_NAME_CHARS = 60 as const;
export const MAX_TABS = 5 as const;
export const CODE_SLOTS = 10 as const;
export const MAX_FILTERS = 16 as const;
export const MAX_TERMS = 6 as const;
export const MIN_TEAM = 6 as const;
export const THIN_COPIES = 100 as const;
export const STAR_COUNTED = 'DA_KDA19' as const;
export const FLAG_COLORS = ['green', 'blue', 'red', 'purple', 'orange'] as const;
export const LEVEL_BANDS = [
  { from: 0, to: 7 },
  { from: 8, to: 8 },
  { from: 9, to: 9 },
  { from: 10, to: 255 },
] as const;
export const SHOP_ODDS = [
  [100, 0, 0, 0, 0],
  [100, 0, 0, 0, 0],
  [75, 25, 0, 0, 0],
  [55, 30, 15, 0, 0],
  [45, 33, 20, 2, 0],
  [30, 40, 25, 5, 0],
  [16, 30, 43, 10, 1],
  [15, 20, 32, 30, 3],
  [10, 17, 25, 33, 15],
  [5, 10, 20, 40, 25],
] as const;
export const MIN_FPS = 8.0 as const;
export const MAX_FPS = 60.0 as const;
export const SERVER_OFF = 'off' as const;

/** What [`PlanEdit::AddComp`] put in the new plan. */
export type AddCompReport = {
  /** The units the new plan got, in order: at least one. */
  added: Array<string>;
  /** Ids the catalog lacks, or copies past the cap: skipped. */
  skipped: Array<string>;
};

/** A unit's, trait's, emblem's or completed item's icon, by its id. */
export type ArtIcon = { id: string; icon: string | null };

/**
 * The icon to draw for each unit, trait, emblem and completed item of the set pack
 * (`art_manifest`), by id.
 */
export type ArtManifest = {
  units: Array<ArtIcon>;
  traits: Array<ArtIcon>;
  emblems: Array<ArtIcon>;
  items: Array<ArtIcon>;
};

/** One of the player's augments. */
export type Augment = {
  /**
   * Riot's id. More than one when several augments share the icon and the round it came in
   * doesn't say which it is; none for an icon that isn't known.
   */
  ids: Array<string>;
  /** Of several, the first's: the plain version's, mostly. */
  name: string | null;
  tier: Tier | null;
  /** The round it first showed in; `None` when it was there before the reader was. */
  since: Stage | null;
};

export type BadgeFinish = {
  /** The group's champions, then the rest, each the cheapest first. */
  units: Array<BadgeUnit>;
  /** The share of its boards that came first or second. */
  top2: number;
};

export type BadgeUnit = {
  unit_id: string;
  name: string;
  cost: number;
  /** In the match's group. Sona, who has Collab every match, isn't. */
  grouped: boolean;
};

/** The player's units on a planning board. */
export type BoardRead = {
  /** The capture time of the frame it was read from, Unix ms. */
  t_ms: number;
  /**
   * Another player's units (red bars) are in sight: a PvE round's monsters, or a fight's first
   * moments.
   */
  enemies: boolean;
  /**
   * A panel (a tooltip) lies over part of it: units under it aren't among these. Live, the gate
   * keeps such a board from being read; only the tools that read cuts by themselves see one.
   */
  covered: boolean;
  /** The player has a unit in the hand: the hexes are outlined. */
  dragging: boolean;
  /** Its place among `units`, where that's known. */
  in_hand: number | null;
  /** Board first, then bench; each top to bottom, left to right. */
  units: Array<BoardUnit>;
  /** The instruments on it, which have no bar; `None` when they couldn't be told. */
  instruments: Array<Instrument> | null;
};

/** The board Snapshot would copy: `planner_board`, and the `planner://board` event. */
export type BoardSeen = {
  /**
   * Units on it, summons and ones that couldn't be told included; 0 when no board has been
   * seen this match.
   */
  units: number;
};

/** One of the player's units, found by its health bar. */
export type BoardUnit = {
  spot: string;
  /** 1 to 3, or `None` when the bar's emblem couldn't be read. */
  star: number | null;
  /**
   * Which champion it is, by its set pack id; `None` when that isn't sure. In a [`Reading`]
   * it's what the one picture says, in the [`GameState`] what the match so far does
   * ([`crate::units`]).
   */
  unit_id: string | null;
  /**
   * How large it's drawn, in percent: [`USUAL_SIZE`], but for a dummy that has grown taller than
   * any champion.
   */
  size: number;
  /** The health bar, emblem to frame end, in frame pixels. */
  bar: Px;
  /** Where its model is drawn, around and below the bar, in frame pixels: what identifies it. */
  body: Px;
};

export type Breakdown = {
  /**
   * The ranked boards with exactly this one's champions, and its emblems. With too few of those,
   * the ones of its size with a champion or two changed.
   */
  games: number;
  exact: boolean;
  avg_place: number;
  /** Everyone on the board, in the order asked. */
  units: Array<Holder>;
  /** By [`Levels::EACH`]. */
  levels: Array<LevelBoard>;
  /** Best first, as the lists below. */
  emblems: Array<EmblemPick>;
  joins: Array<JoinPick>;
  swaps: Array<SwapPick>;
  /** The components a board uses, the most first. */
  components: Array<ComponentUse>;
};

/** Thief's Gloves are alone in one. */
export type Build = { item_ids: Array<string>; average: number; boards: number };

export type BuildRow = {
  /**
   * One item, or a whole build: the held items first, as held, then the rest. Thief's Gloves are
   * a whole build alone.
   */
  item_ids: Array<string>;
  /** Copies that held it. */
  count: number;
  avg_place: number;
  /** `avg_place` minus that of every copy the rows were ranked among. Lower is better. */
  delta: number;
  /** On fewer than [`THIN_COPIES`]. */
  thin: boolean;
};

export type Builds = {
  unit_id: string;
  holding: Array<string>;
  /** Every copy of the unit with three finished items; `None` when the pack has none. */
  average: Outcome | null;
  /** The copies holding every held item; `None` when the pack has none. */
  held: Outcome | null;
  /** Whole builds around the held items. */
  builds: Array<BuildRow>;
  /** Every item to add to the held ones that some copy did add, best first. */
  items: Array<BuildRow>;
};

/**
 * Everything the planner can put on a board.
 *
 * Ids are unique within each list; every trait id a unit lists, and every `grants_trait`, is in
 * `traits`; every item in `components` is in `items`; `planner_id`s are unique among the units
 * that have one.
 */
export type Catalog = {
  /** The TFT set, e.g. 19. */
  set: number;
  /** The pack's Data Dragon version (e.g. "16.23.1"); shown in Settings. */
  version: string;
  /** Sorted by cost, then name. */
  units: Array<CatalogUnit>;
  /** Sorted by name. */
  traits: Array<CatalogTrait>;
  /** Sorted by kind, then name. */
  items: Array<CatalogItem>;
  /** What the traits summon onto the board. */
  summons: Array<CatalogSummon>;
};

export type CatalogItem = {
  /** Riot's id, e.g. "DA_InfinityEdge". */
  id: string;
  name: string;
  kind: ItemKind;
  /** The two components a crafted item is made from; `None` when it isn't crafted. */
  components: [string, string] | null;
  /** The trait id an emblem grants; `None` for everything else. */
  grants_trait: string | null;
  icon: string | null;
};

/**
 * A unit a trait puts on the board once enough of its units are planned. It's no champion: it
 * stands on one hex, counts toward no trait, isn't in team codes and never marks the shop.
 */
export type CatalogSummon = {
  /** The game data's id, e.g. "TFT19_Demonvision_InfernalIdol". */
  id: string;
  name: string;
  /** The trait that summons it. */
  trait_id: string;
  /** How many of the trait the plan needs for it to appear (counted as tallies count). */
  count: number;
  /**
   * It empowers the allies on the hexes next to it (Beach Pop's instruments), so it lands next to
   * its trait's units and the board shows its reach.
   */
  empowers_adjacent: boolean;
  /** The trait's icon: the pack has no art for summons. */
  icon: string | null;
};

export type CatalogTrait = {
  /** Riot's id, e.g. "DA_IonicSpark19". */
  id: string;
  name: string;
  /**
   * Units needed for each tier, ascending and positive. A distinct unit counts once; an
   * emblem counts once for a unit that doesn't already have the trait.
   */
  breakpoints: Array<number>;
  /** None for a trait of a set this app doesn't know. */
  kind: TraitKind | null;
  /** Who has it depends on the lobby (Collab). */
  lobby_dependent: boolean;
  icon: string | null;
};

export type CatalogUnit = {
  /** Riot's id, e.g. "DA_Jinx19". */
  id: string;
  /**
   * Display name, unique in the catalog, with variants told apart: "K/DA Akali",
   * "True Damage Akali".
   */
  name: string;
  /** The name on shop cards and nameplates, shared by variants: "Akali" for both Akalis. */
  base_name: string;
  /** 1-7 (Set 19's Baron Nashor costs 7). */
  cost: number;
  /** Trait ids, in the pack's order. */
  traits: Array<string>;
  /** Attack range in hexes (1 is melee); `None` when the pack doesn't know. */
  range: number | null;
  role: Role;
  /**
   * Team slots the unit takes, at least 1: 1 for nearly every unit, 2 for Baron Nashor. Every
   * unit stands on one hex.
   */
  slots: number;
  /**
   * The unit's id in the game's Team Planner codes (`0x001`-`0xfff`; Set 19 runs
   * `0x3e9`-`0x44f`), read against this catalog's set only: ids are reused across sets.
   * `None` when unknown; such a unit can't be exported in a team code.
   */
  planner_id: number | null;
  /** Data Dragon URL; the app serves it from its art cache. */
  icon: string | null;
};

/** Why an epoch began. */
export type Cause = { kind: 'start' } | { kind: 'restart' } | ({ kind: 'new_match' } & NewMatch);

/** How much better boards with the change placed: below 0 is better. */
export type Change = {
  delta: number;
  /** The boards with it. */
  games: number;
};

/** Boards that all of these are true of: a champion, say, and what they hold or don't. */
export type Choice = { all: Array<Part> };

export type ChordStatus = {
  /** As set ("Ctrl+H"); empty when it’s off. */
  keys: string;
  /** Why it doesn’t work (another app holds it), while that lasts. */
  problem: string | null;
};

/** The game's client area in physical screen pixels. */
export type ClientRect = { x: number; y: number; width: number; height: number };

/** What the badge and its card show. */
export type CollabBadge = {
  trait_id: string;
  /** Everyone with Collab this match, the cheapest first. */
  units: Array<BadgeUnit>;
  /** How the group's late boards placed; `None` without stats for it. */
  late: Late | null;
  /** The boards to end on, the best for the group first. */
  finishes: Array<BadgeFinish>;
};

/** The card, and the badge it belongs to as shares of the game's client area. */
export type CollabCard = { badge: CollabBadge; x: number; y: number; w: number; h: number };

/**
 * The arguments of `planner_collab_pick`: pick a group for this game, or (`None`) go back to
 * what the game shows.
 */
export type CollabPickArgs = { group: number | null };

/** Who has Collab, as the game's own panels have shown it this match. */
export type CollabSeen = {
  /** Everyone with it, off its tooltip. */
  everyone: Latest<Array<string>> | null;
  /** Whether a unit has it, off the unit's panel. */
  units: { [key in string]: Latest<boolean> };
};

/** Where the game's Collab group stands, for the planner UI. */
export type CollabStatus = {
  /** The lobby trait's id. */
  trait_id: string;
  /** Units that have it every game. */
  always: Array<string>;
  /** Every group, by index: the picker lists them. */
  groups: Array<Array<string>>;
  /**
   * Groups still possible from what the shop and the panels have shown, by index, in order. All
   * of them before any evidence.
   */
  left: Array<number>;
  /** The game's group: the player's pick, else the one the tooltip showed, else the one left. */
  group: number | null;
  /** The player's pick for this game. */
  picked: number | null;
  /** Champions the shop or their panel showed with Collab, in catalog order. */
  seen: Array<string>;
  /** Champions they showed without it, in catalog order. */
  ruled_out: Array<string>;
  /**
   * The evidence against the game's group (or, while none is settled, the groups left): 0
   * when everything they have shown fits it.
   */
  against: number;
};

export type CompCarrier = { unit_id: string; item_ids: Array<string> };

export type CompGroup = {
  /** The terms left out, by their place. */
  without: Array<number>;
  average: number | null;
  rows: Array<CompRow>;
};

export type CompRow = {
  key: string;
  name: string;
  average: number;
  boards: number;
  /** Where the trait it's named after stands on these boards. */
  depth: TraitStep | null;
  /** Who holds items on its usual board, then who else is on it. */
  carriers: Array<CompCarrier>;
  unit_ids: Array<string>;
  /** The level it's played for. */
  level: number;
};

export type CompSlice = {
  count: number;
  avg_place: number;
  top4_rate: number;
  win_rate: number;
  lineup: StatsLineup | null;
};

export type ComponentUse = { item_id: string; per_board: number };

export type Countdown = { version: string; left_ms: number; from_ms: number };

export type Depth = { count: number; average: number | null; boards: number };

/** A trait's breakpoints side by side. */
export type Depths = {
  trait_id: string;
  /** The one typed. */
  picked: number | null;
  /** The average without the trait among the terms. */
  without: number | null;
  steps: Array<Depth>;
};

/**
 * `planner_set_done`'s arguments: the player ticks a champion off (they have the stars they want,
 * so its marks stop for the rest of the match), or takes the tick back.
 */
export type DoneArgs = {
  /** A [`buddy_set::CatalogUnit`] id. */
  unit_id: string;
  done: boolean;
};

/** A value read once that doesn't follow from the trusted one. */
export type Doubt<T> = {
  value: T;
  /** The capture time of the cut it was read from, Unix ms. */
  t_ms: number;
};

/** Why `planner_edit` refused an edit. Nothing changed. */
export type EditError = {
  code: EditErrorCode;
  /** One line for a log or a toast. */
  message: string;
};

export type EditErrorCode =
  | 'stale_revision'
  | 'unknown_unit'
  | 'unknown_trait'
  | 'unknown_plan'
  | 'bad_index'
  | 'bad_hex'
  | 'occupied'
  | 'too_many_copies'
  | 'too_many_tabs'
  | 'nothing_to_undo'
  | 'bad_name'
  | 'not_a_code'
  | 'other_set'
  | 'no_known_units'
  | 'broke';

/** What `planner_edit` returns when it applies an edit. */
export type EditOutcome = {
  /** The state after the edit; the same as the `planner://state` event it also sends. */
  state: PlanState;
  /** What the edit has to tell the user beyond the new state. `None` for most edits. */
  report: EditReport | null;
};

/** News about an applied edit, for the UI that asked for it. */
export type EditReport =
  ({ kind: 'import' } & ImportReport) | ({ kind: 'add_comp' } & AddCompReport);

export type EmblemComp = {
  key: string;
  /** The comp's boards holding the emblem. */
  count: number;
  /** Against the comp's other boards at the same final level. Lower is better. */
  delta: number;
};

export type EmblemHolder = {
  unit_id: string;
  /** Boards where this unit held it. */
  count: number;
  /** Against boards at the same level where the unit stood without it. Lower is better. */
  delta: number;
};

export type EmblemPick = {
  item_id: string;
  /** Who on the board holds it most. */
  holder: string | null;
  delta: number;
  /** The boards with it. */
  games: number;
};

/** A comp's numbers over its boards with an emblem and over those without. */
export type EmblemSplit = { key: string; with: CompSlice | null; without: CompSlice | null };

/**
 * One stretch of readings that belong together: the hub starts a new one, and forgets every
 * reading and every pipeline's memory, at each capture restart and each new match. A reading
 * is only ever applied, and a cut only ever kept, in the epoch it was captured in.
 */
export type Epoch = {
  /** Counts up from 0 with each new epoch: what tells a consumer the state started over. */
  generation: number;
  cause: Cause;
};

/** Averages are placements, so lower is better. Lists are best first unless they say otherwise. */
export type Explored = {
  /** The ranked boards with every term. */
  boards: number;
  /** `None` on too few boards, here and below. */
  average: number | null;
  /**
   * The same terms at each final level, whichever were asked about, and at each star of the last
   * champion typed.
   */
  levels: LevelGrid;
  /** By term, the average without it. Components go together. */
  without: Array<number | null>;
  depths: Array<Depths>;
  /** What the components make. */
  slams: Array<Slam>;
  /** Who holds the items typed, when no champion was. Artifacts and radiants first. */
  held: Array<HeldItem>;
  /** Who carries with the traits typed, most often first. */
  carries: Array<ItemHolder>;
  /** By champion typed. */
  builds: Array<UnitBuilds>;
  /** Of a champion typed with no other. */
  special: UnitSpecial | null;
  comps: Array<CompGroup>;
  units: Array<WithUnit>;
  items: Array<Slam>;
  traits: Array<WithTrait>;
};

export type ExportRefusal = 'empty' | 'too_many' | 'no_id';

/** Boards that any of these is true of. */
export type Filter = { any: Array<Choice> };

/** A finish as it suits a match. */
export type Finish = {
  unit_ids: Array<string>;
  /** How many of the match's Collab group are in it. */
  kept: number;
  /** The share of its boards that came first or second, and first. */
  top2: number;
  win: number;
};

/** How some boards placed. */
export type Finishes = {
  boards: number;
  /** These are `None` on too few boards. */
  average: number | null;
  adjusted: number | null;
  /** Shares of the boards. */
  top4: number;
  win: number;
};

/** Against the board as it is. `None` and left out are those on too few boards. */
export type Fit = {
  joins: Change | null;
  /** By who leaves, best first. */
  replaces: Array<Replaced>;
};

/**
 * The colour of a board's flag, on its tab and on the shop's cards. A board keeps the one it opened
 * with until its tab closes.
 */
export type FlagColor = 'green' | 'blue' | 'red' | 'purple' | 'orange';

/** The game's tooltip text for one set, trimmed to what the planner shows. */
export type GameData = {
  set: number;
  /** The game build it describes ("rls-19.2.0.6144448..."), when the source says. */
  release: string | null;
  /** Where it came from: "metatft". */
  source: string;
  /** When it was downloaded, Unix ms. */
  fetched_ms: number;
  /** Role id ("DA_Role_MagicFighter") → the name the game shows ("Magic Fighter"). */
  roles: { [key in string]: string };
  traits: Array<TraitText>;
  units: Array<UnitText>;
  items: Array<ItemText>;
};

/** The game state: what is known of every field, by the readings so far ([`Known`]). */
export type GameState = {
  /** What the newest frame showed. */
  scene: Scene;
  /** When that frame was captured, Unix ms. */
  scene_ms: number;
  stage: Known<Stage>;
  /** Seconds left in the current phase. Never held: out of sight, it has no value. */
  timer: Known<number>;
  level: Known<number>;
  xp: Known<Xp>;
  /** The shop odds by cost, percent, 1-cost first: by the trusted level, so as good as it is. */
  odds: [number, number, number, number, number] | null;
  gold: Known<number>;
  /** The streak shown by the flame, as a count. */
  streak: Known<number>;
  shop: Known<Array<ShopSlot>>;
  /** The player list, a row for each place from the top. */
  players: [
    Known<Player>,
    Known<Player>,
    Known<Player>,
    Known<Player>,
    Known<Player>,
    Known<Player>,
    Known<Player>,
    Known<Player>,
  ];
  /** The loading screen this match began with, if it was seen: every player and their name. */
  loading: Loading | null;
  /**
   * The player's units as last seen on a planning board: held through fights, scouting and
   * anything else that hides it.
   */
  board: Known<BoardRead>;
  /** The player's trait list, as last read whole. */
  traits: Known<TraitsRead>;
  /** The player's augments, in the order they came. */
  augments: Known<Array<Augment>>;
  /** Who has Collab this match, so far as the game has shown it. */
  collab: CollabSeen;
  /** Each region's pipeline. */
  lanes: { [key in string]: Lane };
  /** When and why the readings last started over: a capture restart or a new match. */
  epoch: Epoch;
};

export type GameStatus = {
  pid: number;
  client: ClientRect;
  foreground: boolean;
  minimized: boolean;
};

export type HeldBy = {
  unit_id: string;
  /** How many copies of the champion held it. */
  count: number;
  /** How they placed against the champion's others, as its own items list has it. */
  delta: number;
};

/** A champion the player has. */
export type HeldChampion = {
  unit_id: string;
  /** The best copy's, 1 to 3. */
  star: number;
};

export type HeldItem = {
  item_id: string;
  /**
   * The boards these are of, and their average. For an artifact or a radiant, boards of every
   * rank.
   */
  boards: number;
  average: number | null;
  /** Most often first, or those an artifact or a radiant does most for, with their `usual`. */
  holders: Array<ItemHolder>;
};

export type HeldRows = { unit_id: string; rows: Array<TableRow> };

/**
 * A hex on the player's half of the board, as the player sees it: row 0 is the front row (next
 * to the midline, drawn at the top), row 3 the back row; col 0 is the left, 6 the right. Rows 1
 * and 3 are drawn half a hex to the right of rows 0 and 2.
 *
 * Every unit stands on one hex, Baron Nashor too: he takes two team slots
 * ([`buddy_set::CatalogUnit::slots`]), not two hexes.
 */
export type Hex = { row: number; col: number };

export type Holder = {
  unit_id: string;
  /** Its best build, an emblem of the board last; empty for one that seldom holds items. */
  item_ids: Array<string>;
};

/** A champion's finished builds with the items, against those without them. */
export type HolderRow = {
  unit_id: string;
  /** How many builds have them, and the share of all the champion's. */
  boards: number;
  share: number;
  /** Estimates, as `adjusted` is. */
  with: number;
  without: number;
};

/** How an import went, when it made a plan. */
export type ImportReport = {
  /** The units the new plan got, in slot order: at least one. */
  added: Array<string>;
  /**
   * Planner ids in the code that no catalog unit has, in slot order: skipped, and the UI
   * says so ("1 unknown skipped").
   */
  unknown_ids: Array<number>;
  /** The set name the code carried: the catalog's (`"TFTSet19"`) or `"None"` (a PBE client). */
  set: string;
};

/** An instrument on the board. */
export type Instrument = {
  spot: string;
  /**
   * How much of a band of teal cloth lies across it, in percent: a pan flute's, which the drums
   * and the maracas don't have.
   */
  band: number;
};

export type ItemHolder = {
  unit_id: string;
  average: number | null;
  /** What all its finished builds average, when that is what to compare with. */
  usual: number | null;
  boards: number;
  /** Its usual build. */
  item_ids: Array<string>;
};

/** In the catalog's order. */
export type ItemKind = 'component' | 'completed' | 'radiant' | 'artifact' | 'emblem' | 'special';

export type ItemOn = { item_id: string; average: number; boards: number };

export type ItemText = {
  id: string;
  /** The line of stats it gives, a template like a trait's `desc`: values with stat icons. */
  stats?: string;
  /** What it does, a template too. */
  desc?: string;
  /** The curve table rows the templates read, by the name they use. */
  curves?: { [key in string]: Array<[number, number]> };
  /**
   * What is known of the templates' `<TFTAttribute>` values, by attribute id. One that grows with
   * the game's stages has a value for each.
   */
  attributes?: { [key in string]: Array<number> };
};

export type ItemsOn = {
  /** All its finished builds there: what these compare with. */
  average: number | null;
  items: Array<ItemOn>;
};

export type JoinPick = {
  unit_id: string;
  delta: number;
  /** The boards with it. */
  games: number;
};

/** One field as the game state knows it. */
export type Known<T> = {
  /** The last trusted value, held while the field is out of sight; `None` until there is one. */
  value: T | null;
  /**
   * The capture time of the newest cut that showed the value, read or skipped as unchanged,
   * Unix ms; 0 without a value.
   */
  confirmed_ms: number;
  /** The capture time of the first cut that showed the value, Unix ms; 0 without a value. */
  changed_ms: number;
  /**
   * As of the newest cut the field's lane took. A lane that stops taking cuts leaves it as it
   * was, so what must be current checks the time too ([`Known::fresh`]).
   */
  sight: Visibility;
  /**
   * The text recognized in the newest read, for debugging; empty when there was none, and for
   * the regions that don't keep theirs (the shop, the player list, the board).
   */
  raw: string;
  /** A value read once and not trusted yet. */
  doubt: Doubt<T> | null;
};

/** How one region's pipeline is doing. */
export type Lane = {
  /** The capture time of the frame its latest reading came from, Unix ms. */
  t_ms: number;
  /** The capture time of the newest cut it took, read or skipped as unchanged, Unix ms. */
  seen_ms: number;
  /** How long its latest read took, ms. */
  ms: number;
  /** Cuts read, and cuts skipped because they hadn't changed since the last read. */
  reads: number;
  skipped: number;
  /** Reads that panicked; the pipeline is made anew after each. */
  panics: number;
  /** Why the lane last failed, if it has; it stops reading once it keeps failing. */
  error: string | null;
};

/** The share of late boards that came in each place. */
export type Late = {
  collab: [number, number, number, number, number, number, number, number];
  others: [number, number, number, number, number, number, number, number];
};

/**
 * The last a source knew of something, and when that was. The value stands while its source
 * can't see it (the screen reader's board through a fight), and [`Latest::since`] tells one that is
 * current from one that isn't.
 */
export type Latest<T> = {
  value: T;
  /**
   * When the source last saw that it was so, Unix ms. It moves on while the value stays the
   * same and in sight.
   */
  as_of_ms: number;
};

/** How the board and those close to it placed at a final level. */
export type LevelBoard = {
  /** The one played most there; empty when none stands out. */
  unit_ids: Array<string>;
  /** `None` on too few boards. */
  average: number | null;
  boards: number;
};

/** How boards placed at some final levels. */
export type LevelCell = {
  /** `None` on too few boards. */
  average: number | null;
  boards: number;
};

/** How boards placed by final level, and by a champion's star. */
export type LevelGrid = {
  /** Whose stars. */
  unit_id: string | null;
  /** All the boards, by [`Levels::EACH`]. */
  all: Array<LevelCell>;
  /** Three stars first; a star hardly any board has is left out. */
  stars: Array<StarRow>;
};

/** Final levels, from the first to the last. */
export type Levels = { from: number; to: number };

/** The loading screen before a match: a card for each player. */
export type Loading = {
  /** When this loading screen was first and last seen, Unix ms. */
  since_ms: number;
  seen_ms: number;
  /** Its cards, the top row left to right, then the bottom one. */
  cards: Array<LoadingCard>;
};

/** One player on the loading screen. */
export type LoadingCard = {
  /** `None` when it couldn't be read (another script). */
  name: string | null;
  /** The local player's card, its name in gold. */
  you: boolean;
};

/** A new match began: what was captured after `since_ms` is the new match's. */
export type NewMatch = {
  /** The last time the old match was seen under way, Unix ms. */
  since_ms: number;
  /** The read that settled it, Unix ms. */
  at_ms: number;
};

/**
 * A rectangle as fractions of the game window's client area: `x` and `y` are the top-left
 * corner, `0 <= x`, `0 <= y`, `x + w <= 1`, `y + h <= 1`, `w > 0`, `h > 0`. It doesn't depend
 * on DPI or window size; the overlay, which covers the client area, scales it to pixels.
 */
export type NormRect = { x: number; y: number; w: number; h: number };

export type Outcome = { count: number; avg_place: number };

export type OverviewPack = {
  set: number;
  patch: string;
  platform: string;
  lobby_floor_score: number;
  /** The lowest rank counted, when the server says. */
  rank: Rank | null;
  /** Whose rank that is. */
  rank_by: RankedBy;
  /** How all of the pack's boards placed; `None` is an average player's. */
  average: SampleAverage | null;
  sampled_boards: number;
  /** With `emblems`, of the pack `explorer_boards` came with, as its keys are good for no other's. */
  comps: Array<StatsComp>;
  /** The craftable completed items the builds count: the Items tab's. */
  items: Array<string>;
  /** The three items each champion does best with, by unit id: the tooltips'. */
  preferred: { [key in string]: Array<string> };
  /**
   * Who holds each item most, by item id: the tooltips' too. Artifacts and radiants, with whom
   * they do most for, are in it once the ranked boards are here.
   */
  held_by: { [key in string]: Array<HeldBy> };
  emblems: Array<StatsEmblem>;
  /**
   * Which ranked boards a search and an opened comp have to work with, as a name that changes
   * when they do; `None` until they are here.
   */
  explorer_boards: string | null;
  /** Whether those are this pack's: while they download, or can't be, the ones before it stay. */
  explorer_status: StatsStatus;
};

/** Boards with a term, or without it. */
export type Part = { without: boolean } & (
  | { kind: 'unit'; id: string; star: number; exact: boolean }
  | { kind: 'item'; id: string; on: string | null }
  | { kind: 'trait'; id: string; count: number }
  | { kind: 'component'; id: string }
);

/** A comp: units on hexes, and the traits the player's emblems add to. */
export type Plan = {
  /** Opaque, made by Rust when the plan is created, never reused, and unique among plans. */
  id: string;
  /** Non-empty, trimmed, at most [`MAX_NAME_CHARS`] characters. Names needn't be unique. */
  name: string;
  source: PlanSource;
  /**
   * The player named it, so it's kept; one that isn't lasts the match. Plans written before this
   * was known are all kept.
   */
  saved: boolean;
  /**
   * In the order they were added; edits keep the order (a removed unit leaves no gap).
   * The same unit may appear more than once; trait tallies count each distinct unit once.
   * Edits address units by their index in this list.
   */
  units: Array<PlanUnit>;
  /**
   * What the units' traits summon, in catalog order, each once. Kept in step with `units`
   * by Rust (see the [module docs](self#summons)); empty in plans written before summons.
   */
  summons: Array<PlanSummon>;
  /**
   * "+1" traits: [`buddy_set::CatalogTrait`] ids in catalog order, one per emblem. Each adds one to
   * its trait's count, as an emblem the player holds would; only traits that have an emblem
   * ([`buddy_set::Catalog::has_emblem`]). Part of the board: undo and `clear` cover it.
   */
  bonus_traits: Array<string>;
  /** When the plan last changed (units, +1 traits or name), Unix ms. */
  updated_ms: number;
  /** Always 2. It stays because older versions of the app refuse a plan without it. */
  schema: number;
};

/**
 * A change to the plans. `index` is a position in the active plan's `units`. A new plan goes at the
 * end of the list and becomes the active one; it isn't saved until the player names it.
 */
export type PlanEdit =
  | { kind: 'add'; unit_id: string; hex: Hex | null }
  | { kind: 'remove'; index: number }
  | { kind: 'replace'; index: number; unit_id: string }
  | { kind: 'place'; index: number; hex: Hex }
  | { kind: 'swap'; a: number; b: number }
  | { kind: 'adjust_bonus'; trait_id: string; add: boolean }
  | { kind: 'place_summon'; index: number; hex: Hex }
  | { kind: 'fill'; unit_ids: Array<string> }
  | { kind: 'clear' }
  | { kind: 'undo' }
  | { kind: 'new'; name: string | null }
  | { kind: 'duplicate'; plan_id: string }
  | { kind: 'save_as'; name: string }
  | { kind: 'load'; plan_id: string }
  | { kind: 'rename'; plan_id: string; name: string }
  | { kind: 'delete'; plan_id: string }
  | { kind: 'close'; plan_id: string }
  | { kind: 'light'; plan_id: string; on: boolean }
  | { kind: 'light_only'; plan_id: string }
  | { kind: 'import'; code: string; name: string | null }
  | {
      kind: 'add_comp';
      name: string | null;
      unit_ids: Array<string>;
      bonus_traits: Array<string>;
      browsed: boolean;
    };

/**
 * Who made a plan: always the player. It stays because older versions of the app refuse a
 * `plans.json` without it.
 */
export type PlanSource = 'mine';

/**
 * Everything the planner UI shows, sent whole after every change (`planner_state`,
 * `planner_edit`, and the `planner://state` event).
 */
export type PlanState = {
  /**
   * Goes up by one with each edit Rust applies, and only then: never for a refused edit,
   * nor when only `dirty` or `error` change. `planner_edit` takes the revision the UI last saw
   * and refuses the edit if it isn't the current one, so an index never points at the wrong unit.
   */
  revision: number;
  /** The active plan, whole. */
  active: Plan;
  /**
   * Every plan, the active one and the ones not [`Plan::saved`] included, in list order: new plans
   * go at the end. Only the active one, and a saved one in a tab, can be [`PlanSummary::empty`]. There is always one.
   */
  plans: Array<PlanSummary>;
  /** The open plans, in tab order ([`crate::tabs`]). The active one is always among them. */
  tabs: Array<Tab>;
  /** Some change isn't on disk yet (the write is pending, or failed and will be retried). */
  dirty: boolean;
  /**
   * One line the user should see about storage, e.g. "plans.json was damaged; restored the
   * last good copy". Not for refused edits: those come back from `planner_edit`.
   */
  error: string | null;
  /** Whether [`crate::PlanEdit::Undo`] has something to undo. */
  can_undo: boolean;
  /** Each open plan as a game team code, or why it can't be one, in the order of `tabs`. */
  team_codes: Array<TeamCodeExport>;
};

/** The strip to draw now, emitted as `planner://strip`. Each one replaces the previous one whole. */
export type PlanStrip = {
  /** A row for each lit plan with a champion in it, in tab order. Empty hides the strip. */
  rows: Array<StripRow>;
};

/** A plan in the plan list, without its board. */
export type PlanSummary = {
  id: string;
  name: string;
  source: PlanSource;
  /** As [`Plan::saved`]. */
  saved: boolean;
  /** The plan's unit ids in plan order, duplicates included, for portraits in the list. */
  unit_ids: Array<string>;
  /** As [`Plan::bonus_traits`]: the same champions with another emblem are another board. */
  bonus_traits: Array<string>;
  /** It has no units and no +1 traits. Unless it's saved, another plan takes its place. */
  empty: boolean;
};

/** A summon on the board (see the [module docs](self#summons)). */
export type PlanSummon = {
  /** A [`buddy_set::CatalogSummon`] id. */
  summon_id: string;
  /** Its hex, free of units and other summons; `None` only when the board has no free hex. */
  hex: Hex | null;
};

/**
 * One unit in a plan. The shop marks every one until it's ticked off. A plan has no star levels:
 * it picks champions, as the game's own planner does.
 * Older files may carry a unit's `marks`, `stars` or shop `goal`, which are ignored.
 */
export type PlanUnit = {
  /** A [`buddy_set::CatalogUnit`] id. */
  unit_id: string;
  /**
   * Where it stands; `None` while the board has no free hex (there is no bench): every board edit
   * places such a unit as soon as one frees up. Placed units never share a hex.
   */
  hex: Hex | null;
};

/** The arguments of `planner_edit`. */
export type PlannerEditArgs = { expected_revision: number; edit: PlanEdit };

/** One row of the player list. */
export type Player = {
  /** The row, 0 at the top: the list is ordered by HP, so this is the player's place. */
  slot: number;
  /**
   * Empty for the local player, whose row shows no name; `None` when the name is covered or
   * couldn't be read.
   */
  name: string | null;
  hp: number | null;
  /** The local player's row. */
  you: boolean;
  /**
   * Which of the other players this is ([`crate::players`]): theirs for the whole match,
   * whatever their place and whether or not their name reads. `None` for the local player,
   * and for a row whose name is covered.
   */
  id: number | null;
};

/** A rectangle in whole frame pixels. */
export type Px = { x: number; y: number; w: number; h: number };

/**
 * The lowest rank counted. Emerald counts everyone in the games the server collects, all of them
 * Emerald lobbies.
 */
export type Rank = 'emerald' | 'diamond' | 'master' | 'grandmaster' | 'challenger';

/** Whose rank it is. */
export type RankedBy = 'player' | 'lobby';

export type Region = 'na' | 'euw' | 'kr';

export type Replaced = {
  unit_id: string;
  delta: number;
  /** The boards with it. */
  games: number;
};

/** What a unit does in a fight. A role this enum doesn't know reads as Unknown. */
export type Role = 'tank' | 'fighter' | 'assassin' | 'caster' | 'carry' | 'specialist' | 'unknown';

/** Players or lobbies of a rank and above, in some regions. */
export type Sample = { by: RankedBy; rank: Rank; regions: Array<Region> };

/**
 * How all of a pack's boards placed: 4.5, a half and an eighth for whole lobbies, and better for
 * the higher ranks alone.
 */
export type SampleAverage = { avg_place: number; top4_rate: number; win_rate: number };

/** What a frame shows. */
export type Scene = 'off' | 'dimmed' | 'unsure' | 'carousel' | 'fight' | 'away' | 'home';

/** The marks as the overlay gets them. */
export type SentMarks = {
  /** Only while the performance log is open, and only on marks that changed. */
  timing?: Timing;
  /** Don't draw these marks after this time, Unix ms, even if nothing replaces them. */
  expires_ms: number;
  /** At most one per slot, by `index` ascending. Empty clears the overlay. */
  marks: Array<ShopMark>;
};

/** How the app reaches the catalog server. Older files may also hold a `token`, which is ignored. */
export type ServerSettings = {
  /**
   * Empty means [`DEFAULT_SERVER_URL`], which is never written to the file, so an update can
   * move it; [`ServerSettings::OFF`] means none.
   */
  server_url: string;
  /** Whose games the ranked stats count. */
  sample: Sample;
};

export type Settings = {
  /** Mark the shop cards of the lit plans. */
  shop_marks: boolean;
  /** Shop reads per second. */
  shop_fps: number;
  /** Show the game-state reader's debug panel in dev builds. */
  show_stats_window: boolean;
  /** Show the plan strip over the game. */
  plan_strip: boolean;
  /** Show the Collab badge over the game. */
  collab_badge: boolean;
  /**
   * Read what nothing shows yet too: the timer, gold, XP, streak and augments
   * (`buddy_gamestate::Region::EXTRAS`).
   */
  read_extras: boolean;
  /** Log how long everything takes while the game is open, in dev builds (`dev/perf.rs`). */
  log_performance: boolean;
  /** The chord that toggles the planner panel over the game; empty turns it off. */
  hotkey: string;
  /** The chord that opens it on a snapshot of the player's own board; empty turns it off. */
  board_hotkey: string;
  /** The catalog server, for a newer set pack and the ranked stats. */
  server: ServerSettings;
  /** Start with Windows. `None` until an installed build has turned it on (`startup.rs`). */
  start_with_windows: boolean | null;
  /** The welcome has been read. False only for a new install, which has no settings file. */
  welcomed: boolean;
  /**
   * Where the button sits, as fractions of the game's client area (its centre). `None`
   * puts it at the default spot.
   */
  button_pos: Spot | null;
  /**
   * Where the planner panel sits, as fractions of the game's client area (its centre), once
   * the player has dragged it. `None` puts it over the board.
   */
  panel_pos: Spot | null;
  /**
   * Where dev builds' debug panel sits, once the player has dragged it: its top-right corner,
   * not its centre, so its header stays put as it collapses. `None` puts it in the game's
   * bottom-right corner.
   */
  stats_pos: Spot | null;
  /** The debug panel is down to its header. */
  stats_collapsed: boolean;
  /**
   * Where the plan strip sits, once the player has dragged it, as shares of the room it has to
   * move in, not its centre (`windows/strip.rs`). `None` puts it in the game's bottom-left corner.
   */
  strip_pos: Spot | null;
  /** The plan strip's size, set by its grip: 1 is 106 pixels tall on a 1440-tall game. */
  strip_scale: number;
  /**
   * Where the Collab badge sits, as fractions of the game's client area (its centre), once the
   * player has dragged it. `None` puts it over the shop's lock.
   */
  collab_pos: Spot | null;
};

/** A frame drawn around a shop card. */
export type ShopMark = {
  /** The slot, 0-4 from the left. */
  index: number;
  /**
   * The slot's `rect`. The overlay draws the frame so name, cost and portrait stay
   * uncovered.
   */
  rect: NormRect;
  /** Only some of the card's candidates are planned: draw a "?". */
  ambiguous: boolean;
  /**
   * The one champion this card is marked for, which its tick box ticks off; `None` when it
   * could be either of two (an "Akali" card with both planned), so it gets no box.
   */
  unit_id: string | null;
  /** With two plans lit, the flag of each that wants the card, in tab order. Empty while one is. */
  flags: Array<FlagColor>;
};

/** One shop slot: the champion's name as read, or `None` for an empty (bought) slot. */
export type ShopSlot = { name: string | null };

/** An item, and who holds it most. */
export type Slam = {
  item_id: string;
  average: number | null;
  boards: number;
  holder: string | null;
};

/** What `planner_snapshot` returns. */
export type SnapshotOutcome = {
  /** The state after it; the same as the `planner://state` event it also sends. */
  state: PlanState;
  /** Champions put in the plan: at least one. */
  added: number;
  /** Units on the board left out of the plan because they couldn't be told. */
  unread: number;
  /** Copies left out past [`crate::MAX_COPIES`]. */
  extra: number;
  /** The round the board is from ("3-2"), when known. */
  round: string | null;
  /** The board was still changing when it was copied. */
  changing: boolean;
  /** The emblems on the board could be told: the plan has them. */
  emblems_read: boolean;
  /** Every champion the player has, on the board or the bench, by id. */
  held: Array<HeldChampion>;
};

/**
 * A window's place as fractions of the game's client area, so it keeps it at any window size: its
 * centre, unless the setting says otherwise.
 */
export type Spot = { x: number; y: number };

/** The stage and round, "2-1". */
export type Stage = { stage: number; round: number };

export type StarRow = {
  /** Three is four too. */
  star: number;
  cells: Array<LevelCell>;
};

/** What the debug panel gets. */
export type StatePayload = {
  state: GameState;
  /** What the app itself uses; null until it's sampled. */
  usage: Usage | null;
  /** When this was sent, Unix ms: the fields' ages count from it. */
  now_ms: number;
  /** The window is down to its header. */
  collapsed: boolean;
};

export type StatsComp = {
  /** Stable within one comp generation only. */
  key: string;
  name: string;
  core: Array<string>;
  carries: Array<string>;
  trait_ids: Array<string>;
  /** Boards assigned to the comp. */
  count: number;
  avg_place: number;
  top4_rate: number;
  win_rate: number;
  play_rate: number;
  /** The most common board at each level 7 to 10, ascending; may be empty. */
  lineups: Array<StatsLineup>;
};

export type StatsEmblem = {
  item_id: string;
  /** Boards holding at least one. */
  count: number;
  avg_place: number;
  /** Against every board at the same final level without it; `None` when no level compares. */
  delta: number | null;
  comps: Array<EmblemComp>;
  holders: Array<EmblemHolder>;
};

export type StatsLineup = {
  level: number;
  /** Sorted unit ids; each unit once. */
  unit_ids: Array<string>;
  /** Boards that fielded exactly these units at this level. */
  count: number;
};

/**
 * What the panel shows of the stats: everything but the ranked builds, which it asks for one unit at
 * a time (`stats_builds`).
 */
export type StatsOverview = {
  status: StatsStatus;
  /** When the pack shown was last confirmed current, Unix ms. */
  fetched_ms: number | null;
  pack: OverviewPack | null;
};

/** Where the stats stand. */
export type StatsStatus =
  | { kind: 'off' }
  | { kind: 'loading' }
  | { kind: 'ready' }
  | { kind: 'error'; message: string }
  | { kind: 'other_set'; set: number };

export type Status = {
  /** The game window, when it's open. */
  game: GameStatus | null;
  capturing: boolean;
  /** The shop-read rate achieved over the last few seconds. */
  read_fps: number;
  /** The last shop read's time, in ms. */
  read_ms: number | null;
  /**
   * One line about something that keeps the shop marks from working (no English OCR, an
   * unsupported resolution), shown in the panel header and in Settings.
   */
  notice: string | null;
  last_error: StatusError | null;
  /** The planner's chord. */
  hotkey: ChordStatus;
  /** The chord for the player's own board. */
  board_hotkey: ChordStatus;
  /** The shop marks are on (`Settings::shop_marks`). */
  shop_marks: boolean;
  /** This build has the game-state reader's debug panel. */
  debug_panel_available: boolean;
  /** The version running. */
  version: string;
  /** The newer version that installs once the player isn't in a game. */
  update: string | null;
};

export type StatusError = { message: string; t_ms: number };

/** A plan on the strip. */
export type StripRow = {
  /** With two plans lit, this one's flag. `None` while one is, as on the shop's cards. */
  flag: FlagColor | null;
  /** Each champion in the plan once, by cost then name. Never empty. */
  units: Array<StripUnit>;
};

/** A champion on the strip. */
export type StripUnit = {
  unit_id: string;
  name: string;
  cost: number;
  /** The player's best copy, 1 to 3; `None` while they have none. */
  star: number | null;
  /** Ticked off this match: the shop doesn't mark it. */
  done: boolean;
};

export type SwapPick = {
  out: string;
  into: string;
  delta: number;
  /** The boards with it. */
  games: number;
};

/** An open board. */
export type Tab = {
  plan_id: string;
  color: FlagColor;
  /** The shop marks its champions. */
  lit: boolean;
  /** A comp the player opened and has done nothing with: not changed, saved nor its flag clicked. */
  browsed: boolean;
};

/**
 * The boards every filter leaves, and what is on them. The rows are in no order, and one on fewer
 * than [`MIN_BOARDS`] is left out.
 */
export type Table = {
  total: Finishes;
  /** How every board there is placed, whatever is asked: what an average is good or bad beside. */
  overall: number | null;
  /** Really placed, at each of [`Levels::EACH`], whichever were asked about. */
  levels: Array<LevelCell>;
  /** Champions at each star. */
  stars: Array<TableRow>;
  /** Items on anyone. */
  items: Array<TableRow>;
  /** Items on each champion a filter asks for. */
  held: Array<HeldRows>;
  /** Everyone who holds the items that filters ask for on anyone; none when they ask for none. */
  holders: Array<HolderRow>;
  /** Traits at a breakpoint, and no further. */
  traits: Array<TableRow>;
  /** By the comp's key; an empty one for the boards of no comp. */
  comps: Array<TableRow>;
};

export type TableRow = {
  id: string;
  /** A champion's star, or a trait's breakpoint. */
  at: number | null;
  /** Who holds the item most. */
  holder: string | null;
  boards: number;
  /** These are `None` on too few boards. */
  average: number | null;
  adjusted: number | null;
  /** Shares of the boards. */
  top4: number;
  win: number;
};

/** An open plan as a team code: its units in plan order, each once. */
export type TeamCodeExport =
  | { kind: 'ok'; code: string }
  | {
      kind: 'refused';
      reason: ExportRefusal;
      /** For `no_id`: the unit ids without a planner id, in plan order. Empty otherwise. */
      missing: Array<string>;
    };

/** One thing the player typed. */
export type Term =
  | { kind: 'unit'; id: string; star: number; exact: boolean }
  | { kind: 'item'; id: string; on: string | null }
  | { kind: 'trait'; id: string; count: number }
  | { kind: 'component'; id: string };

/** One box, as fractions of the ticks window. */
export type TickBox = {
  /** The card's slot, 0-4 from the left. */
  index: number;
  /** The champion a click ticks off. */
  unit_id: string;
  /** The mark's "?": only one of the card's variants is planned. */
  ambiguous: boolean;
  /** The colour of the frame's right side, which the box sits on; `None` while it's gold. */
  flag: FlagColor | null;
  x: number;
  y: number;
  w: number;
  h: number;
};

/** How rare an augment is: the colour its icon is drawn in. */
export type Tier = 'silver' | 'gold' | 'prismatic';

/** What the overlay times the painting of marks from (src/perf.ts). */
export type Timing = {
  /** "shown" when they have a mark the last ones hadn't, or else "cleared". */
  what: string;
  /** When the frame they're for was captured, Unix ms. */
  captured_ms: number;
};

export type TraitEffect = {
  min_units: number;
  max_units: number;
  /** Riot's style for the tier: 1 bronze, 2 silver, 3 unique, 4 gold, 5 prismatic. */
  style: number;
  /** The tier's line, a template like `desc`. */
  desc: string;
  /** Community Dragon's `@Name@` values, when the source gives them instead of curves. */
  variables?: { [key in string]: number };
};

/**
 * What a trait is: an origin (a band or genre), a class (a fighting role), or a unit's own
 * ("Freestyle"), which one unit brings alone.
 */
export type TraitKind = 'origin' | 'class' | 'unique';

/** A row of the trait list. */
export type TraitRow = {
  /** The trait's name, as the set pack spells it; `None` when the row couldn't be read. */
  name: string | null;
  /**
   * How many different champions with it are on the board, emblems counted; K/DA counts their
   * stars. 0 when the row couldn't be read.
   */
  count: number;
  /** It has reached its first tier; `false` when the row couldn't be read. */
  active: boolean;
};

export type TraitStep = { trait_id: string; count: number };

export type TraitText = {
  id: string;
  name: string;
  /** The description template: tags like `<TFTCurveTable row=".." column="1"/>` read `curves`. */
  desc: string;
  effects: Array<TraitEffect>;
  /** Text the game shows under the tiers (what a summon scales with, a keyword's rules). */
  post_desc: string;
  /** The trait's curve table rows by name. */
  curves: { [key in string]: Array<[number, number]> };
  /**
   * `<TFTAttribute>` values the export could resolve without a game, by attribute id: one
   * per star level.
   */
  attributes?: { [key in string]: Array<number> };
};

/** The trait list. */
export type TraitsRead = {
  /** Top to bottom. */
  rows: Array<TraitRow>;
  /** How many traits there are besides, when the list is full; `None` when that couldn't be read. */
  more: number | null;
};

export type UiKind = 'render' | 'slow_frame' | 'input' | 'call' | 'paint';

/** One kind of thing a window timed since its last report. */
export type UiSpan = {
  kind: UiKind;
  /** Which: a component, a command, an input event, the script behind a slow frame. */
  what: string;
  /** How long each took and how long ago it began, ms. */
  calls: Array<[number, number]>;
};

export type UnitBuilds = {
  unit_id: string;
  /** All its finished builds here: what the ones below compare with. */
  average: number | null;
  builds: Array<Build>;
  /** What its builds with each item average. */
  items: Array<ItemOn>;
};

/** The artifacts and radiants on a champion, on boards of every rank. */
export type UnitSpecial = {
  unit_id: string;
  artifacts: ItemsOn;
  /**
   * Whatever items and components are typed: one is made of an item it holds, so boards that still
   * have the plain one say nothing of it.
   */
  radiants: ItemsOn;
};

export type UnitText = {
  id: string;
  role: string | null;
  /** Set for a champion that has to be unlocked in the game. */
  unlock: Unlock | null;
};

export type Unlock = {
  /** The player level it needs, when it needs one. */
  level: number | null;
  /**
   * The condition as the game words it, values filled in: "Only 1 champion in the 2 front rows
   * of the battlefield." Several conditions are joined with " / ", as the game does.
   */
  text: string;
};

export type Usage = {
  /** Percent of the whole machine's CPU since the sample before; null for the first in a while. */
  cpu: number | null;
  /** Bytes. */
  memory: number;
};

/** How a field looked in the newest cut its lane took. */
export type Visibility = 'seen' | 'doubted' | 'unreadable' | 'hidden';

export type WithTrait = { trait_id: string; count: number; average: number | null; boards: number };

export type WithUnit = { unit_id: string; average: number | null; boards: number };

/** XP toward the next level, "2/6". */
export type Xp = { current: number; needed: number };
