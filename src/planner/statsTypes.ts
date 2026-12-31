// Stats (src-tauri/src/stats.rs, crates/link/src/stats.rs): the server's stats pack, shown only for
// what the player picks by hand. Placements are final boards; a delta below 0 placed better.

import type { Rank, RankedBy } from '../api';

export const STATS_COMMANDS = {
  /** () => StatsOverview */
  overview: 'stats_overview',
  /** ({ unit_id, holding }) => Builds | null (null with no pack). */
  builds: 'stats_builds',
  /** ({ unit_ids }) => Finish[], the best for that Collab group first; none with no pack. */
  finishes: 'stats_finishes',
  /** ({ terms, levels }) => Explored; refused with text while the boards aren't here. */
  explore: 'stats_explore',
  /** ({ team, unit_id, levels }) => Fit; refused as `explore` is. */
  fit: 'stats_fit',
  /** ({ ask }) => CompView; refused as `explore` is. */
  openComp: 'stats_open_comp',
  /** () => EmblemSplit[]; refused as `explore` is. */
  emblemSplit: 'stats_emblem_split',
} as const;

/** One thing searched for (crates/link/src/boards/explorer). */
export type Term =
  /** At this star or better, or at exactly it. */
  | { kind: 'unit'; id: string; star: number; exact: boolean }
  /** A finished item or an emblem: on this champion, or for null whoever holds it. */
  | { kind: 'item'; id: string; on: string | null }
  /** At this breakpoint, and no further. */
  | { kind: 'trait'; id: string; count: number }
  /** All of these together: something they make. */
  | { kind: 'component'; id: string };
/** Final levels, from the first to the last. */
export interface Levels {
  from: number;
  to: number;
}
/** How boards placed by final level (levels.ts), and by a champion's star. */
export interface LevelGrid {
  /** Whose stars. */
  unit_id: string | null;
  /** All the boards. */
  all: LevelCell[];
  /** Three stars first; a star hardly any board has is left out. */
  stars: { star: number; cells: LevelCell[] }[];
}
export interface LevelCell {
  /** Null on too few boards. */
  average: number | null;
  boards: number;
}
/** The ranked boards with every term. Averages are placements, null on too few boards; lists are
 * best first unless they say otherwise. A delta is one of these less another, as they are. */
export interface Explored {
  boards: number;
  average: number | null;
  /** At every level, whichever were picked, and by the stars of the last champion typed. */
  levels: LevelGrid;
  /** By term, the average without it. Components go together. */
  without: (number | null)[];
  depths: TraitDepths[];
  /** What the components make. */
  slams: Slam[];
  /** Who holds the items typed, when no champion was. */
  held: { item_id: string; holders: ItemHolder[] }[];
  /** Who carries with the traits typed, most often first. */
  carries: ItemHolder[];
  /** By champion typed. */
  builds: UnitBuilds[];
  comps: CompGroup[];
  units: WithUnit[];
  items: Slam[];
  traits: WithTrait[];
}
/** A trait's breakpoints side by side. */
export interface TraitDepths {
  trait_id: string;
  /** The one typed. */
  picked: number | null;
  /** The average without the trait among the terms. */
  without: number | null;
  steps: { count: number; average: number | null; boards: number }[];
}
/** An item, and who holds it most. */
export interface Slam {
  item_id: string;
  average: number | null;
  boards: number;
  holder: string | null;
}
export interface ItemHolder {
  unit_id: string;
  average: number | null;
  boards: number;
  /** Its usual build. */
  item_ids: string[];
}
export interface UnitBuilds {
  unit_id: string;
  /** All its finished builds here: what the ones below compare with. */
  average: number | null;
  /** Thief's Gloves are alone in one. */
  builds: { item_ids: string[]; average: number; boards: number }[];
  /** What its builds with each item average. */
  items: ItemOn[];
  artifacts: ItemOn[];
  /** Whatever items are typed, with what all its builds there average. */
  radiants: { average: number | null; items: ItemOn[] };
}
export interface ItemOn {
  item_id: string;
  average: number;
  boards: number;
}
export interface CompGroup {
  /** The terms left out, by their place. */
  without: number[];
  average: number | null;
  rows: CompRow[];
}
export interface CompRow {
  key: string;
  name: string;
  average: number;
  boards: number;
  /** Where the trait it's named after stands on these boards. */
  depth: { trait_id: string; count: number } | null;
  /** Who holds items on its usual board, the main carry first; then who else is on it. */
  carriers: { unit_id: string; item_ids: string[] }[];
  unit_ids: string[];
  /** The level it's played for, and the champion it rerolls. */
  level: number;
  reroll: string | null;
}
export interface WithUnit {
  unit_id: string;
  average: number | null;
  boards: number;
}
export interface WithTrait {
  trait_id: string;
  count: number;
  average: number | null;
  boards: number;
}
/** A champion on a board (crates/link/src/boards/fit.rs), against ranked boards with the board as it
 * is; what too few boards did is left out. */
export interface Fit {
  /** As one more. */
  joins: Change | null;
  /** In for each of these, best first. */
  replaces: (Change & { unit_id: string })[];
}
export interface Change {
  delta: number;
  games: number;
}
/** A comp opened up, and the player's picks (crates/link/src/boards/comp). */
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
  /** All the comp's boards, by the stars of its main carry. */
  levels: LevelGrid;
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
/** A board many players end on with Sona, whom Collab unlocks. */
export interface Finish {
  /** Sorted, with her. */
  unit_ids: string[];
  /** How many of the match's Collab group are in it. */
  kept: number;
  /** The share of its boards that came first or second, and first. */
  top2: number;
  win: number;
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

/** How all of a pack's boards placed: better than an average player's for the higher ranks alone. */
export interface SampleAverage {
  avg_place: number;
  top4_rate: number;
  win_rate: number;
}

export interface OverviewPack {
  set: number;
  patch: string;
  platform: string;
  lobby_floor_score: number;
  /** The lowest rank counted, when the server says. */
  rank: Rank | null;
  /** Whose rank that is. */
  rank_by: RankedBy;
  /** Null is an average player's. */
  average: SampleAverage | null;
  sampled_boards: number;
  /** Best first. */
  comps: StatsComp[];
  /** The craftable completed items the builds count. */
  items: string[];
  /** The three items each champion does best with, by unit id; one nobody finished three on has
   * none. */
  preferred: Record<string, string[]>;
  emblems: StatsEmblem[];
  /** Which ranked boards there are to search, as a name that changes when they do; null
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
