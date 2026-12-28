// The team planner's contract, mirrored by hand from `crates/planner` (Rust is the source; its
// doc comments hold the full invariants). The JSON is snake_case, enums with data are tagged
// with `kind`, and Rust `Option`s are always present and `null` when empty. The shared fixtures
// in `crates/planner/tests/fixtures/` are checked against these types by `types.test.ts`.
//
// Only Rust writes plan state: send a `PlanEdit` with the revision you last rendered, and
// render the `PlanState` that comes back. Search and trait tallies run here, over the Catalog.

// ---------------------------------------------------------------------------------------------
// Tauri commands and events (crates/planner/src/api.rs). Arguments are snake_case.

export const COMMANDS = {
  /** () => PlanState */
  state: 'planner_state',
  /** (PlannerEditArgs) => EditOutcome; rejects with an EditError. */
  edit: 'planner_edit',
  /** () => Catalog */
  catalog: 'planner_catalog',
  /** () => void: hides the panel and gives TFT the focus back. */
  close: 'planner_close',
  /** () => void: opens the panel, or closes it when it's open (the floating button's click). */
  toggle: 'planner_toggle',
  /** () => void: forgets where the panel was dragged and puts it back over the board. */
  resetSpot: 'planner_reset_spot',
  /** () => CollabStatus | null: this game's Collab group as far as the shop has shown it; null
   * when the set has no known groups. */
  collab: 'planner_collab',
  /** ({ args: CollabPickArgs }) => CollabStatus | null, after the change. */
  collabPick: 'planner_collab_pick',
  /** () => string[]: the unit ids ticked off this match, whose shop marks have stopped. */
  doneList: 'planner_done_list',
  /** () => BoardSeen */
  board: 'planner_board',
  /** () => SnapshotOutcome; rejects with an EditError. */
  snapshot: 'planner_snapshot',
  /** ({ args: DoneArgs }) => string[]: the same list after the change. */
  done: 'planner_done',
} as const;

export const EVENTS = {
  /** PlanState, after any change: edits, and dirty or error changing. */
  state: 'planner://state',
  /** ShopMarks, when they change, now and then while they don't, and on a watchdog clear. */
  marks: 'planner://marks',
  /**
   * CollabStatus, when what the shop has shown of the game's Collab group or the player's pick
   * changes, and when a new game starts.
   */
  collab: 'planner://collab',
  /** string[], when the champions ticked off change, a new match's empty list included. */
  done: 'planner://done',
  /** BoardSeen, when the board Snapshot would copy gains or loses a unit, and when a
   * new match forgets it. */
  board: 'planner://board',
  /** PlanStrip, when it changes or hides, and now and then while it shows. */
  strip: 'planner://strip',
} as const;

// ---------------------------------------------------------------------------------------------
// Catalog (crates/planner/src/catalog.rs)

/** Trait ids whose members depend on the lobby (Collab): tallies count only fixed contributions. */
export const LOBBY_DEPENDENT: readonly string[] = ['DA_Collab19'];

/** Set 19's origins and classes, as Rust's `ORIGINS` and `CLASSES` (crates/planner catalog.rs). */
export const ORIGINS: readonly string[] = [
  'DA_Collab19',
  'DA_DemonVision19',
  'DA_EDM19',
  'DA_GlitterBomb19',
  'DA_Heartsteel19',
  'DA_Heavenscale19',
  'DA_Illbeats19',
  'DA_IonicSpark19',
  'DA_Jazz19',
  'DA_KDA19',
  'DA_OceanSong19',
  'DA_Pentakill19',
  'DA_RnB19',
  'DA_TrueDamage19',
  'DA_Virtuosos19',
];
export const CLASSES: readonly string[] = [
  'DA_Arcanist19',
  'DA_Bodyguard19',
  'DA_Choreographer19',
  'DA_Encore19',
  'DA_Frontman19',
  'DA_Hitmaker19',
  'DA_Juggernaut19',
  'DA_Manager19',
  'DA_Mosher19',
  'DA_Prodigy19',
  'DA_Renegade19',
  'DA_Swiftstriker19',
  'DA_Trickshot19',
];

/** Rust's `TraitKind::of`: Unique for a one-unit trait, else from ORIGINS and CLASSES. */
export function traitKindOf(id: string, oneUnit: boolean): TraitKind | null {
  if (oneUnit) return 'unique';
  if (ORIGINS.includes(id)) return 'origin';
  if (CLASSES.includes(id)) return 'class';
  return null;
}

/**
 * Units a trait puts on the board once enough of its units are planned, which the set pack
 * leaves out, as [id, name, trait id, count, empowers adjacent]: Set 19's Rock summons the
 * Infernal Idol (named just Idol) at 3, and Beach Pop gives the Maracas at 3 and the Pan Flute at 5, instruments
 * that empower the allies next to them.
 */
export const SUMMONS: readonly (readonly [string, string, string, number, boolean])[] = [
  ['TFT19_Demonvision_InfernalIdol', 'Idol', 'DA_DemonVision19', 3, false],
  ['TFT19_Maracas', 'Maracas', 'DA_OceanSong19', 3, true],
  ['TFT19_Panflute', 'Pan Flute', 'DA_OceanSong19', 5, true],
];

/** Every unit, trait and item the planner can use. Ids are Riot's and irregular: look up by id. */
export interface Catalog {
  set: number;
  /** Data Dragon version, e.g. "16.23.1". */
  version: string;
  /** Sorted by cost, then name. */
  units: CatalogUnit[];
  /** Sorted by name. */
  traits: CatalogTrait[];
  /** Sorted by kind (ItemKind order), then name. */
  items: CatalogItem[];
  /** SUMMONS whose trait the pack has, in that order. */
  summons: CatalogSummon[];
}

/** A unit a trait summons: one hex, no traits, not in team codes or shop marks. */
export interface CatalogSummon {
  id: string;
  name: string;
  /** The trait that summons it. */
  trait_id: string;
  /** How many of the trait the plan needs, counted as tallies count. */
  count: number;
  /** It empowers the allies next to it (an instrument): it lands beside its trait's units and
   * the board shows its reach. */
  empowers_adjacent: boolean;
  /** The trait's icon: the pack has no art for summons. */
  icon: string | null;
}

export interface CatalogUnit {
  id: string;
  /** Unique, variants told apart: "K/DA Akali". */
  name: string;
  /** The shop card's name, shared by variants: "Akali". */
  base_name: string;
  /** 1-7. */
  cost: number;
  traits: string[];
  /** Attack range in hexes (1 is melee); null when unknown. */
  range: number | null;
  role: Role;
  /** Team slots it takes, at least 1 (Baron Nashor: 2). Every unit stands on one hex. */
  slots: number;
  /** Team Planner code id (0x001-0xfff), for this set only; null: can't be exported. */
  planner_id: number | null;
  icon: string | null;
}

export type Role = 'tank' | 'fighter' | 'assassin' | 'caster' | 'carry' | 'specialist' | 'unknown';

export interface CatalogTrait {
  id: string;
  name: string;
  /** Ascending and positive. A distinct unit counts once; an emblem once for a unit without the trait. */
  breakpoints: number[];
  /** Carried by exactly one unit. */
  unique: boolean;
  /** Origin, class or unique; null for a trait the planner doesn't know. */
  kind: TraitKind | null;
  lobby_dependent: boolean;
  icon: string | null;
}

/** What a trait is: an origin (a band or genre), a class (a fighting role), or a unit's own. */
export type TraitKind = 'origin' | 'class' | 'unique';

/** How the roster is grouped in the champion browser. Origin and Class need every shared trait
 * to have a kind; without, the browser offers Trait (every shared trait) instead. */
export type RosterGroup = 'cost' | 'origin' | 'class' | 'trait' | 'name';

export const ITEM_KINDS = [
  'component',
  'completed',
  'radiant',
  'artifact',
  'emblem',
  'special',
] as const;
export type ItemKind = (typeof ITEM_KINDS)[number];

export interface CatalogItem {
  id: string;
  name: string;
  kind: ItemKind;
  /** The two components of a crafted item. */
  components: [string, string] | null;
  /** Emblems only: the trait id granted. */
  grants_trait: string | null;
  icon: string | null;
}

// ---------------------------------------------------------------------------------------------
// Plans (crates/planner/src/plan.rs)

export const PLAN_SCHEMA = 2;
export const BOARD_ROWS = 4;
export const BOARD_COLS = 7;
/** Copies of one champion a plan can hold. */
export const MAX_COPIES = 2;
export const MAX_NAME_CHARS = 60;
/** Auto-placement's columns for front-liners: rows 0 then 1, from the middle out. */
export const FRONT_FILL: readonly number[] = [3, 2, 4, 1, 5, 0, 6];
/** Auto-placement's columns for the rest: rows 3 then 2, from the corners in. */
export const BACK_FILL: readonly number[] = [0, 6, 1, 5, 2, 4, 3];

/**
 * Row 0 is the front (drawn at the top), 3 the back; col 0-6 left to right. Rows 1 and 3 are
 * drawn half a hex right. Every unit stands on one hex.
 */
export interface Hex {
  row: number;
  col: number;
}

/** The shop marks every one until it's ticked off. A plan has no star levels: it picks champions,
 * as the game's planner does. */
export interface PlanUnit {
  unit_id: string;
  /** null: off the board. Placed units never share a hex. */
  hex: Hex | null;
}

/** Which champions have Collab this game (crates/planner/src/collab.rs): one of the set's
 * groups, picked by the player or settled by what the shop's cards have shown. */
export interface CollabStatus {
  trait_id: string;
  /** Units that have it every game (Sona). */
  always: string[];
  /** Every group, by index. */
  groups: string[][];
  /** Groups still possible from what the shop has shown, by index; all before any evidence. */
  left: number[];
  /** The game's group: the player's pick, else the one group left. */
  group: number | null;
  /** The player's pick for this game. */
  picked: number | null;
  /** Champions the shop showed with Collab, in catalog order. */
  seen: string[];
  /** Champions the shop showed without it, in catalog order. */
  ruled_out: string[];
  /** The shop's reads against the game's group (or the groups left); 0 when everything fits. */
  against: number;
}

/** `planner_collab_pick`'s arguments: null goes back to what the shop shows. */
export interface CollabPickArgs {
  group: number | null;
}

/** A summon on the board. Rust adds and removes it with its trait; units come first, so one
 * landing on its hex moves it. */
export interface PlanSummon {
  summon_id: string;
  /** Free of units and other summons; null only on a full board. */
  hex: Hex | null;
}

/** 'mine' only in v1; 'meta' comps join later. */
export type PlanSource = 'mine';

export interface Plan {
  /** Opaque, made by Rust, unique and never reused. */
  id: string;
  /** Non-empty, trimmed, at most MAX_NAME_CHARS characters; needn't be unique. */
  name: string;
  source: PlanSource;
  /** The player named it, so it's kept; one that isn't lasts the match. */
  saved: boolean;
  /** In the order added; duplicates allowed. Edits address units by index here. */
  units: PlanUnit[];
  /** What the units' traits summon, in catalog order, each once. Kept in step by Rust. */
  summons: PlanSummon[];
  /** One trait id per emblem in catalog order. Each copy adds one to the count. */
  bonus_traits: string[];
  updated_ms: number;
  schema: number;
}

export interface PlanSummary {
  id: string;
  name: string;
  source: PlanSource;
  /** As Plan.saved. */
  saved: boolean;
  /** Plan order, duplicates included. */
  unit_ids: string[];
  /** As the plan's: its emblems. */
  bonus_traits: string[];
  updated_ms: number;
}

export interface PlanState {
  /** +1 per applied edit only; planner_edit refuses a stale expected_revision. */
  revision: number;
  active: Plan;
  /** Every stored plan, the active one and the unsaved ones included, in list order. Never empty. */
  saved: PlanSummary[];
  /** Some change isn't on disk yet. */
  dirty: boolean;
  /** A storage problem to show, e.g. a restored backup. */
  error: string | null;
  can_undo: boolean;
  team_code: TeamCodeExport;
}

// ---------------------------------------------------------------------------------------------
// Edits (crates/planner/src/edit.rs)

export interface PlannerEditArgs {
  expected_revision: number;
  edit: PlanEdit;
}

/** `index`: position in the active plan's units. */
export type PlanEdit =
  /** hex null: Rust places it (or leaves it off the board when nothing fits). */
  | { kind: 'add'; unit_id: string; hex: Hex | null }
  | { kind: 'remove'; index: number }
  /** The hex must fit the unit and be free; onto another unit, use swap. */
  | { kind: 'place'; index: number; hex: Hex }
  | { kind: 'swap'; a: number; b: number }
  /** Moves the summon at `index` to a hex free of units and other summons. */
  | { kind: 'place_summon'; index: number; hex: Hex }
  /** Adds one emblem or removes one copy if present. */
  | { kind: 'adjust_bonus'; trait_id: string; add: boolean }
  /** Removes every unit (and so every summon) and every +1 trait. */
  | { kind: 'clear' }
  | { kind: 'undo' }
  | { kind: 'new'; name: string | null }
  /** Copies the active plan to a new plan, which becomes active. */
  | { kind: 'save_as'; name: string }
  | { kind: 'load'; plan_id: string }
  | { kind: 'rename'; plan_id: string; name: string }
  | { kind: 'delete'; plan_id: string }
  /** `code`: the pasted text; the team code may sit anywhere in it. */
  | { kind: 'import'; code: string; name: string | null }
  /** A comp from the stats pack as a new plan, with its emblems' traits. Rust places the units;
   * `name` null picks one. */
  | { kind: 'add_comp'; name: string | null; unit_ids: string[]; bonus_traits: string[] };

export interface EditOutcome {
  state: PlanState;
  report: EditReport | null;
}

export type EditReport =
  ({ kind: 'import' } & ImportReport) | ({ kind: 'add_comp' } & AddCompReport);

export interface EditError {
  code: EditErrorCode;
  message: string;
}

export type EditErrorCode =
  | 'stale_revision'
  | 'unknown_unit'
  | 'unknown_trait'
  | 'unknown_plan'
  | 'bad_index'
  | 'bad_hex'
  | 'occupied'
  | 'too_many_copies'
  | 'nothing_to_undo'
  | 'bad_name'
  | 'not_a_code'
  | 'other_set'
  | 'no_known_units';

// ---------------------------------------------------------------------------------------------
// Team codes (crates/planner/src/team_code.rs, docs/team-codes.md)

export const CODE_SLOTS = 10;

export type TeamCodeExport =
  { kind: 'ok'; code: string } | { kind: 'refused'; reason: ExportRefusal; missing: string[] };

export type ExportRefusal = 'empty' | 'too_many' | 'no_id';

export interface AddCompReport {
  /** The units the plan got, in order. */
  added: string[];
  /** Units the catalog doesn't know, or copies past the cap, skipped. */
  skipped: string[];
}

export interface ImportReport {
  /** The units the plan got, in slot order. */
  added: string[];
  /** Planner ids the catalog doesn't know, skipped. */
  unknown_ids: number[];
  /** "TFTSet19", or "None" from a PBE client. */
  set: string;
}

// ---------------------------------------------------------------------------------------------
// Shop (crates/planner/src/shop.rs)

/** Fractions (0-1) of the game window's client area; x, y top-left. */
export interface NormRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export type SlotKind = 'empty' | 'unknown' | 'resolved' | 'ambiguous';

export interface ShopSlot {
  kind: SlotKind;
  /** empty/unknown: none; resolved: one; ambiguous: two or more sharing a base name. */
  candidate_ids: string[];
  confidence: number;
  /** Pixels differ from the previous frame: marked only if its name still reads exactly. */
  changed: boolean;
  rect: NormRect;
}

export interface ShopFrame {
  /** A new, higher epoch per window, resize or capture restart; seq restarts at 0. */
  epoch: number;
  seq: number;
  t_ms: number;
  visible: boolean;
  slots: [ShopSlot, ShopSlot, ShopSlot, ShopSlot, ShopSlot];
}

export interface ShopMark {
  index: number;
  rect: NormRect;
  /** Only some candidates planned: draw a "?". */
  ambiguous: boolean;
  /** The champion its tick box ticks off; null (no box) when it could be either of two. */
  unit_id: string | null;
}

/** `planner_done`'s arguments: the player ticks a champion off for the match, or takes it back. */
export interface DoneArgs {
  unit_id: string;
  done: boolean;
}

/** Replaces the previous ShopMarks whole. Stop drawing once the clock passes expires_ms. */
export interface ShopMarks {
  expires_ms: number;
  /** At most one per slot, by index ascending. Empty clears. */
  marks: ShopMark[];
}

// ---------------------------------------------------------------------------------------------
// Snapshot (crates/planner/src/snapshot.rs)

/** The board Snapshot would copy: the last one seen this match, so in a fight the one the last
 * planning phase ended on. */
export interface BoardSeen {
  /** Units on it; 0 when none has been seen this match. */
  units: number;
}

/** What a snapshot did: the plan "My board" holds the player's board, and is active. */
export interface SnapshotOutcome {
  state: PlanState;
  /** Champions put in the plan: at least one. */
  added: number;
  /** Units on the board left out because they couldn't be told. */
  unread: number;
  /** Copies left out past MAX_COPIES. */
  extra: number;
  /** The round the board is from ("3-2"), when known. */
  round: string | null;
  /** The board was still changing when it was copied. */
  changing: boolean;
}

// ---------------------------------------------------------------------------------------------
// The plan strip (crates/planner/src/strip.rs)

export interface StripUnit {
  unit_id: string;
  name: string;
  cost: number;
  /** The player's best copy, 1 to 3; null while they have none. */
  star: number | null;
}

/** Replaces the previous PlanStrip whole: each planned champion once, by cost then name. Empty hides it. */
export interface PlanStrip {
  units: StripUnit[];
}

// ---------------------------------------------------------------------------------------------
// Stats (src-tauri/src/stats.rs, crates/link/src/stats.rs): the server's stats pack, shown only for
// what the player picks by hand. Placements are final boards; a delta below 0 placed better.

export const STATS_COMMANDS = {
  /** () => StatsOverview */
  overview: 'stats_overview',
  /** ({ unit_id, holding }) => Builds | null (null with no pack). */
  builds: 'stats_builds',
  /** ({ holding }) => Exploration; refused with text while the boards aren't here. */
  explore: 'stats_explore',
  /** ({ ask }) => CompView; refused as `explore` is. */
  openComp: 'stats_open_comp',
  /** () => EmblemSplit[]; refused as `explore` is. */
  emblemSplit: 'stats_emblem_split',
} as const;

/** What the player says they have (crates/link/src/explorer.rs). Ids may repeat. */
export interface Holding {
  /** Finished items and emblems. */
  items: string[];
  /** Loose components. */
  components: string[];
  /** Champions the comp must field. */
  units: string[];
}
export interface NextItem {
  item_id: string;
  /** Finished builds with it against those with something else. */
  delta: number;
  /** The share of finished builds with it. */
  used: number;
}
/** A champion usually holding some of the items, and what finishes its build, best first. */
export interface ExploreCarry {
  unit_id: string;
  item_ids: string[];
  next: NextItem[];
}
export interface ExploreComp {
  key: string;
  name: string;
  /** The comp's average placement, moved by what the player's items add to it. */
  expected: number;
  /** Its boards holding everything, and the share of its boards they are. */
  games: number;
  fit: number;
  /** What to make of the components, and the ones left over. */
  crafted: string[];
  left: string[];
  /** The board most played with the items on their usual carries; null when none repeats. */
  lineup: StatsLineup | null;
  carries: ExploreCarry[];
}
export interface Exploration {
  /** The ranked boards holding everything. */
  boards: number;
  /** Best first. */
  comps: ExploreComp[];
  /** Only with no comps: what to let go of, and the boards holding the rest. */
  drops: { id: string; boards: number }[];
}

/** A comp opened up, and the player's picks (crates/link/src/comp.rs). */
export interface CompAsk {
  key: string;
  /** The board it starts from. */
  lineup: string[];
  /** Only its boards with an emblem, or only those without; null for all. */
  with_emblem: boolean | null;
  /** An emblem's item id. */
  emblem: string | null;
  swap: CompSwap | null;
  /** Champions who join, in order. */
  adds: string[];
}
export interface CompSwap {
  out: string;
  into: string;
}
/** Deltas compare the comp's own boards at the same level and number of items; null when too few
 * compare. Every list is best first. */
export interface CompView {
  /** The board the picks make. */
  board: BoardUnit[];
  /** The ranked boards with exactly it. */
  games: number;
  avg_place: number | null;
  emblems: EmblemPick[];
  swaps: SwapPick[];
  /** Who joins at the next team size, then after each one picked. */
  adds: AddList[];
  /** What a board uses, the most first. */
  components: ComponentUse[];
}
export interface BoardUnit {
  unit_id: string;
  /** Its best build, a picked emblem last; empty for one that seldom holds items. */
  item_ids: string[];
  /** There because of a pick. */
  new: boolean;
}
export interface EmblemPick {
  item_id: string;
  games: number;
  delta: number | null;
  /** Who holds it most, at most two. */
  holders: { unit_id: string; share: number }[];
}
export interface SwapPick extends CompSwap {
  games: number;
  delta: number | null;
}
export interface AddPick {
  unit_id: string;
  games: number;
  /** Of the boards that size. */
  share: number;
  delta: number | null;
}
export interface AddList {
  /** The team's size with one of these. */
  size: number;
  picked: string | null;
  units: AddPick[];
}
export interface ComponentUse {
  item_id: string;
  per_board: number;
}
export interface CompSlice {
  count: number;
  avg_place: number;
  top4_rate: number;
  win_rate: number;
  lineup: StatsLineup | null;
}
/** A comp's numbers over its boards with an emblem and those without; null for too few. */
export interface EmblemSplit {
  key: string;
  with: CompSlice | null;
  without: CompSlice | null;
}
/** No payload: the overview changed; ask again. */
export const STATS_EVENT = 'stats';

export type StatsStatus =
  | { kind: 'off' }
  | { kind: 'loading' }
  | { kind: 'ready' }
  | { kind: 'error'; message: string }
  | { kind: 'other_set'; set: number };

export interface StatsOverview {
  status: StatsStatus;
  /** When the pack shown was last confirmed current, Unix ms. */
  fetched_ms: number | null;
  pack: OverviewPack | null;
}

export interface OverviewPack {
  set: number;
  patch: string;
  platform: string;
  lobby_floor_score: number;
  sampled_boards: number;
  /** Best first. */
  comps: StatsComp[];
  /** The craftable completed items the builds count. */
  items: string[];
  emblems: StatsEmblem[];
  /** Which ranked boards Explorer has to work with, as a name that changes when they do; null
   * until they're downloaded. */
  explorer_boards: string | null;
}

export interface StatsLineup {
  level: number;
  /** Sorted; each unit once. */
  unit_ids: string[];
  count: number;
}

export interface StatsComp {
  key: string;
  name: string;
  core: string[];
  carries: string[];
  trait_ids: string[];
  count: number;
  avg_place: number;
  top4_rate: number;
  win_rate: number;
  play_rate: number;
  /** The most common board at each level 7 to 10, ascending; may be empty. */
  lineups: StatsLineup[];
}

export interface EmblemComp {
  key: string;
  count: number;
  /** Against the comp's other boards at the same level. */
  delta: number;
}

export interface EmblemHolder {
  unit_id: string;
  count: number;
  /** Against boards at the same level where the unit stood without it. */
  delta: number;
}

export interface StatsEmblem {
  item_id: string;
  count: number;
  avg_place: number;
  /** Against every board at the same level without it; null when no level compares. */
  delta: number | null;
  comps: EmblemComp[];
  holders: EmblemHolder[];
}

export interface Outcome {
  count: number;
  avg_place: number;
}

export interface BuildRow {
  /** One item, or a whole build: the held items first, as held, then the rest. */
  item_ids: string[];
  count: number;
  avg_place: number;
  /** Against every copy the rows were ranked among. */
  delta: number;
  /** Few copies: listed after the ranked rows, dimmed. */
  thin: boolean;
}

export interface Builds {
  unit_id: string;
  holding: string[];
  /** Every copy of the unit with three finished items; null when there are none. */
  average: Outcome | null;
  /** The copies holding every held item; null when there are none. */
  held: Outcome | null;
  /** Whole builds around the held items; with three held, around the first two. */
  builds: BuildRow[];
  /** Every item some copy added to the held ones, best first; with three held, the choices for
   * the third, the held one among them. */
  items: BuildRow[];
}

// ---------------------------------------------------------------------------------------------
// Fixture shapes (crates/planner/tests/common/mod.rs)

export interface Case<T> {
  name: string;
  note: string;
  value: T;
}

export interface ShopScenario {
  /** A case name in plans.json. */
  plan: string;
  plan_revision: number;
  steps: { now_ms: number; frame: ShopFrame; expect: ShopMarks | null }[];
}
