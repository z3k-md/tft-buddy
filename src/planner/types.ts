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
  /** ({ teams: string[][] }) => (Hex | null)[][]: where each would stand as a new board. */
  arrange: 'planner_arrange',
  /** () => void: hides the panel and gives TFT the focus back. */
  close: 'planner_close',
  /** () => void: opens the panel, or closes it when it's open (the floating button's click). */
  toggle: 'planner_toggle',
  /** () => void: forgets where the panel was dragged and puts it back over the board. */
  resetSpot: 'planner_reset_spot',
  /** () => CollabStatus | null: this game's Collab group as far as the game has shown it; null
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
   * CollabStatus, when what the game has shown of its Collab group or the player's pick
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
  /** Nothing, to the panel each time it opens: focus and select the search box. */
  opened: 'planner://opened',
  /** Nothing, to the panel each time it closes: its page goes on behind the hidden window. */
  closed: 'planner://closed',
  /** Nothing, to the panel when the board chord opens it: take a snapshot. */
  snapshot: 'planner://snapshot',
} as const;

// ---------------------------------------------------------------------------------------------
// Catalog (crates/planner/src/catalog.rs)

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
 * groups, picked by the player or settled by what the game has shown. */
export interface CollabStatus {
  trait_id: string;
  /** Units that have it every game (Sona). */
  always: string[];
  /** Every group, by index. */
  groups: string[][];
  /** Groups still possible from what the shop and the units' panels have shown, by index; all before
   * any evidence. */
  left: number[];
  /** The game's group: the player's pick, else the one the tooltip showed, else the one left. */
  group: number | null;
  /** The player's pick for this game. */
  picked: number | null;
  /** The group the trait's tooltip showed. */
  told: number | null;
  /** Champions the shop or their panel showed with Collab, in catalog order. */
  seen: string[];
  /** Champions they showed without it, in catalog order. */
  ruled_out: string[];
  /** The evidence against the game's group (or the groups left); 0 when everything fits. */
  against: number;
}

/** `planner_collab_pick`'s arguments: null goes back to what the game shows. */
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

export const FLAG_COLORS = ['green', 'blue', 'red', 'purple', 'orange'] as const;
export type FlagColor = (typeof FLAG_COLORS)[number];
/** The most boards open at once: one for each colour. */
export const MAX_TABS = FLAG_COLORS.length;

/** An open board (crates/planner/src/tabs.rs). */
export interface Tab {
  plan_id: string;
  color: FlagColor;
  /** Its flag is up: the shop marks its champions while the highlights are on. At most two are. */
  lit: boolean;
  /** A comp the player opened and has done nothing with yet: the next one browsed takes its tab. */
  browsed: boolean;
}

export interface PlanState {
  /** +1 per applied edit only; planner_edit refuses a stale expected_revision. */
  revision: number;
  active: Plan;
  /** Every stored plan, the active one and the unsaved ones included, in list order. Never empty. */
  saved: PlanSummary[];
  /** The open plans in tab order: the active one, every unsaved one, and saved ones until closed. */
  tabs: Tab[];
  /** Some change isn't on disk yet. */
  dirty: boolean;
  /** A storage problem to show, e.g. a restored backup. */
  error: string | null;
  can_undo: boolean;
  /** Each open plan's code, or why it has none, in the order of `tabs`. */
  team_codes: TeamCodeExport[];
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
  /** Another champion in for the unit at `index`. */
  | { kind: 'replace'; index: number; unit_id: string }
  /** The hex must fit the unit and be free; onto another unit, use swap. */
  | { kind: 'place'; index: number; hex: Hex }
  | { kind: 'swap'; a: number; b: number }
  /** Moves the summon at `index` to a hex free of units and other summons. */
  | { kind: 'place_summon'; index: number; hex: Hex }
  /** Adds one emblem or removes one copy if present. */
  | { kind: 'adjust_bonus'; trait_id: string; add: boolean }
  /** Puts these champions on the board in place of its own; its +1 traits stay. */
  | { kind: 'fill'; unit_ids: string[] }
  /** Removes every unit (and so every summon) and every +1 trait. */
  | { kind: 'clear' }
  | { kind: 'undo' }
  | { kind: 'new'; name: string | null }
  /** Copies the active plan to a new plan, which becomes active. */
  | { kind: 'save_as'; name: string }
  /** Copies a plan's board into a new unsaved plan, which becomes active. */
  | { kind: 'duplicate'; plan_id: string }
  | { kind: 'load'; plan_id: string }
  | { kind: 'rename'; plan_id: string; name: string }
  | { kind: 'delete'; plan_id: string }
  /** Closes a tab: a saved plan with champions stays in the list, any other is gone. */
  | { kind: 'close'; plan_id: string }
  | { kind: 'light'; plan_id: string; on: boolean }
  /** Lights this board and puts out every other. */
  | { kind: 'light_only'; plan_id: string }
  /** `code`: the pasted text; the team code may sit anywhere in it. */
  | { kind: 'import'; code: string; name: string | null }
  /** A comp from the stats pack as a new plan, with its emblems' traits. Rust places the units;
   * `name` null picks one. `browsed` for one to have a look at (Tab). */
  | {
      kind: 'add_comp';
      name: string | null;
      unit_ids: string[];
      bonus_traits: string[];
      browsed: boolean;
    };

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
  | 'too_many_tabs'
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
  /** With two plans lit, the flag of each that wants the card; empty while one is. */
  flags: FlagColor[];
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

/** What a snapshot did: the active plan holds the player's board. */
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
  /** The emblems on the board could be told: the plan has them. */
  emblems_read: boolean;
  /** Every champion the player has, on the board or the bench, by id. */
  held: HeldChampion[];
}

export interface HeldChampion {
  unit_id: string;
  /** The best copy's, 1 to 3. */
  star: number;
}

// ---------------------------------------------------------------------------------------------
// The plan strip (crates/planner/src/strip.rs)

export interface StripUnit {
  unit_id: string;
  name: string;
  cost: number;
  /** The player's best copy, 1 to 3; null while they have none. */
  star: number | null;
  /** Ticked off: the shop doesn't mark it. */
  done: boolean;
}

export interface StripRow {
  /** With two plans lit, this one's flag; null while one is. */
  flag: FlagColor | null;
  /** Each planned champion once, by cost then name. Never empty. */
  units: StripUnit[];
}

/** Replaces the previous PlanStrip whole: a row for each lit plan, in tab order. Empty hides it. */
export interface PlanStrip {
  rows: StripRow[];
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
