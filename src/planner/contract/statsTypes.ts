// Stats (src-tauri/src/data/stats.rs, crates/link/src/stats.rs): the server's stats pack, shown only for
// what the player picks by hand. Placements are final boards; a delta below 0 placed better.

import type { Rank, RankedBy } from '../../api';

export const STATS_COMMANDS = {
  /** () => StatsOverview */
  overview: 'stats_overview',
  /** ({ unit_id, holding }) => Builds | null (null with no pack). */
  builds: 'stats_builds',
  /** ({ unit_ids }) => Finish[], the best for that Collab group first; none with no pack. */
  finishes: 'stats_finishes',
  /** ({ terms, levels }) => Explored; refused with text while the boards aren't here. */
  explore: 'stats_explore',
  /** ({ filters, levels }) => Table; refused as `explore` is. */
  table: 'stats_table',
  /** ({ team, unit_id, levels }) => Fit; refused as `explore` is. */
  fit: 'stats_fit',
  /** ({ unit_ids, bonus_traits }) => Breakdown | null; refused as `explore` is. */
  breakdown: 'stats_breakdown',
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
  /** Who holds the items typed, when no champion was. Artifacts and radiants first. */
  held: HeldItem[];
  /** Who carries with the traits typed, most often first. */
  carries: ItemHolder[];
  /** By champion typed. */
  builds: UnitBuilds[];
  /** Of a champion typed with no other. */
  special: UnitSpecial | null;
  comps: CompGroup[];
  units: WithUnit[];
  items: Slam[];
  traits: WithTrait[];
}
/** Boards with a term, or without it. */
export type Part = Term & { without: boolean };
/** Boards that any of these is true of, each all of its parts
 * (crates/link/src/boards/explorer/table.rs). */
export interface Filter {
  any: { all: Part[] }[];
}
/** The boards every filter leaves, and everything on them. The rows are in no order. */
export interface Table {
  total: Finishes;
  /** How every board there is placed, whatever is asked. */
  overall: number | null;
  /** Really placed, at every level, whichever were picked. */
  levels: LevelCell[];
  /** Champions at each star. */
  stars: TableRow[];
  /** Items on anyone. */
  items: TableRow[];
  /** Items on each champion a filter asks for. */
  held: { unit_id: string; rows: TableRow[] }[];
  /** Everyone who holds the items filters ask for on anyone; none when they ask for none. */
  holders: HolderRow[];
  /** Traits at a breakpoint, and no further. */
  traits: TableRow[];
  /** By the comp's key; an empty one for the boards of no comp. */
  comps: TableRow[];
}
/** A champion's finished builds with some items, against those without them. */
export interface HolderRow {
  unit_id: string;
  /** How many have them, and the share of all the champion's. */
  boards: number;
  share: number;
  /** Estimates, as `adjusted` is. */
  with: number;
  without: number;
}
export interface Finishes {
  boards: number;
  /** How they really placed; null on too few boards. */
  average: number | null;
  /** The estimate a search shows: against boards alike in comp, level and items. */
  adjusted: number | null;
  /** Shares of the boards. */
  top4: number;
  win: number;
}
export interface TableRow extends Finishes {
  id: string;
  /** A champion's star, or a trait's breakpoint. */
  at: number | null;
  /** Who holds the item most. */
  holder: string | null;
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
export interface HeldItem {
  item_id: string;
  /** The boards these are of, and their average. For an artifact or a radiant, boards of every
   * rank. */
  boards: number;
  average: number | null;
  /** Most often first, or those an artifact or a radiant does most for, with their `usual`. */
  holders: ItemHolder[];
}
export interface ItemHolder {
  unit_id: string;
  average: number | null;
  /** What all its finished builds average, when that is what to compare with. */
  usual: number | null;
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
}
/** The artifacts and radiants on a champion, on boards of every rank. */
export interface UnitSpecial {
  unit_id: string;
  artifacts: ItemsOn;
  /** Whatever items are typed. */
  radiants: ItemsOn;
}
export interface ItemsOn {
  /** All its finished builds there: what these compare with. */
  average: number | null;
  items: ItemOn[];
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
/** What the ranked boards say of one board, whoever built it (crates/link/src/boards/breakdown). Its
 * lists of changes are best first. */
export interface Breakdown {
  /** The ranked boards with exactly it; when they're too few, those like it. */
  games: number;
  exact: boolean;
  avg_place: number;
  units: { unit_id: string; item_ids: string[] }[];
  /** By final level (levels.ts). */
  levels: LevelBoard[];
  emblems: EmblemPick[];
  /** Who joins as one more. */
  joins: JoinPick[];
  swaps: SwapPick[];
  /** What a board uses, the most first. */
  components: { item_id: string; per_board: number }[];
}
export interface LevelBoard extends LevelCell {
  /** The one played most there; empty when none stands out. */
  unit_ids: string[];
}
export interface EmblemPick extends Change {
  item_id: string;
  /** Who holds it most. */
  holder: string | null;
}
export interface JoinPick extends Change {
  unit_id: string;
}
export interface SwapPick extends Change {
  out: string;
  into: string;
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
  /** Who holds each item most, most often first, by item id. Artifacts and radiants have whom they
   * do most for, best first, once the ranked boards are downloaded. */
  held_by: Record<string, HeldBy[]>;
  emblems: StatsEmblem[];
  /** Which ranked boards there are to search, as a name that changes when they do; null
   * until they're downloaded. */
  explorer_boards: string | null;
  /** Whether those are this pack's: while they download, or can't be, the ones before it stay. */
  explorer_status: StatsStatus;
}

/** A champion an item's tooltip lists (crates/link/src/held_by.rs). */
export interface HeldBy {
  unit_id: string;
  count: number;
  /** How it places with the item, against its others. */
  delta: number;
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
