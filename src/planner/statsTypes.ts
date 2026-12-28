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

/** What the player says they have (crates/link/src/boards/explorer.rs). Ids may repeat. */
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

/** A comp opened up, and the player's picks (crates/link/src/boards/comp.rs). */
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
