// How the planner screens talk to Rust, the only writer of plan state (crates/planner/README.md).
// `tauriBridge` calls the app's commands; mock.ts stands in for them in a plain browser
// (`bun run vite`, then http://localhost:1430/), in memory, so every screen can be used without
// the app.
import { errorText } from '../../errors';
import { invoke } from '../../perf';
import { listen } from '@tauri-apps/api/event';
import type {
  Breakdown,
  Builds,
  EmblemSplit,
  Finish,
  Fit,
  StatsOverview,
  Explored,
  Filter,
  Levels,
  Table,
  Term,
} from './statsTypes';
import type {
  BoardSeen,
  Catalog,
  CollabPickArgs,
  CollabStatus,
  DoneArgs,
  EditError,
  EditOutcome,
  Hex,
  PlanEdit,
  PlannerEditArgs,
  PlanState,
  SnapshotOutcome,
} from './types';
import { STATS_COMMANDS, STATS_EVENT } from './statsTypes';
import { COMMANDS, EVENTS } from './types';
import type { GameData } from '../tips/gamedata';

/** The game's tooltip text (src-tauri/src/data/gamedata.rs), and the event that says it changed. */
const GAMEDATA_COMMAND = 'planner_gamedata';
const GAMEDATA_EVENT = 'gamedata';

export interface PlannerBridge {
  catalog(): Promise<Catalog>;
  state(): Promise<PlanState>;
  /** Rejects with an EditError; nothing changed then. */
  edit(expected_revision: number, edit: PlanEdit): Promise<EditOutcome>;
  /** Hides the panel and gives TFT the focus back. */
  close(): Promise<void>;
  onState(cb: (s: PlanState) => void): Promise<() => void>;
  onOpened(cb: () => void): Promise<() => void>;
  onClosed(cb: () => void): Promise<() => void>;
  /** Called when the board chord opens the panel. */
  onSnapshot(cb: () => void): Promise<() => void>;
  /** The game's tooltip text for the catalog's set; null when there is none. */
  gamedata(): Promise<GameData | null>;
  /** Called when newer tooltip text is in use (a new patch's). */
  onGamedata(cb: () => void): Promise<() => void>;
  /** This game's Collab group as far as the game has shown it; null when the set has none. */
  collab(): Promise<CollabStatus | null>;
  /** Picks this game's Collab group; null goes back to what the game shows. */
  pickCollab(group: number | null): Promise<CollabStatus | null>;
  onCollab(cb: (c: CollabStatus) => void): Promise<() => void>;
  /** The unit ids ticked off this match: the shop has stopped marking them. */
  done(): Promise<string[]>;
  setDone(unit_id: string, done: boolean): Promise<string[]>;
  onDone(cb: (unit_ids: string[]) => void): Promise<() => void>;
  /** The board Snapshot would copy. */
  board(): Promise<BoardSeen>;
  onBoard(cb: (b: BoardSeen) => void): Promise<() => void>;
  /** Copies it over the active plan, or into a new one when that's saved. Rejects with an
   * EditError. */
  snapshot(): Promise<SnapshotOutcome>;
  /** The stats pack's status, comps and emblems (src-tauri/src/data/stats.rs). */
  stats(): Promise<StatsOverview>;
  /** Where each of these teams would stand as a new board, by its place in the list. */
  arrange(teams: string[][]): Promise<(Hex | null)[][]>;
  /** Everything about the ranked boards with all the player typed. */
  /** `levels` null for all. */
  explore(terms: Term[], levels: Levels | null): Promise<Explored>;
  /** What is on the ranked boards the filters leave; `levels` null for all. */
  table(filters: Filter[], levels: Levels | null): Promise<Table>;
  /** What a champion would change on a board. */
  fit(team: string[], unit_id: string, levels: Levels | null): Promise<Fit>;
  /** How a board placed, the best items on it and what would change it; null when hardly anyone
   * plays it. */
  breakdown(unit_ids: string[], bonus_traits: string[]): Promise<Breakdown | null>;
  /** Every comp's numbers with an emblem on the board and without. */
  emblemSplit(): Promise<EmblemSplit[]>;
  /** A unit's ranked builds holding `holding`; null when there is no pack. */
  statsBuilds(unit_id: string, holding: string[]): Promise<Builds | null>;
  /** The boards to end on with Sona, the best for the match's Collab group first; `group` is empty
   * while it isn't known. */
  finishes(group: string[]): Promise<Finish[]>;
  /** Called when the overview changed; ask again. */
  onStats(cb: () => void): Promise<() => void>;
}

/** A refusal from `planner_edit` as an EditError, whatever shape it arrived in. */
export function asEditError(e: unknown): EditError {
  if (e && typeof e === 'object' && 'code' in e && 'message' in e) return e as EditError;
  return { code: 'bad_index', message: errorText(e) };
}

export function tauriBridge(): PlannerBridge {
  return {
    catalog: () => invoke<Catalog>(COMMANDS.catalog),
    state: () => invoke<PlanState>(COMMANDS.state),
    edit: (expected_revision, edit) => {
      const args: PlannerEditArgs = { expected_revision, edit };
      return invoke<EditOutcome>(COMMANDS.edit, { args }).catch((e: unknown) => {
        throw asEditError(e);
      });
    },
    close: () => invoke<void>(COMMANDS.close),
    onState: (cb) => listen<PlanState>(EVENTS.state, (e) => cb(e.payload)),
    onOpened: (cb) => listen(EVENTS.opened, () => cb()),
    onClosed: (cb) => listen(EVENTS.closed, () => cb()),
    onSnapshot: (cb) => listen(EVENTS.snapshot, () => cb()),
    gamedata: () => invoke<GameData | null>(GAMEDATA_COMMAND),
    onGamedata: (cb) => listen(GAMEDATA_EVENT, () => cb()),
    collab: () => invoke<CollabStatus | null>(COMMANDS.collab),
    pickCollab: (group) => {
      const args: CollabPickArgs = { group };
      return invoke<CollabStatus | null>(COMMANDS.collabPick, { args });
    },
    onCollab: (cb) => listen<CollabStatus>(EVENTS.collab, (e) => cb(e.payload)),
    done: () => invoke<string[]>(COMMANDS.doneList),
    setDone: (unit_id, done) => {
      const args: DoneArgs = { unit_id, done };
      return invoke<string[]>(COMMANDS.done, { args });
    },
    onDone: (cb) => listen<string[]>(EVENTS.done, (e) => cb(e.payload)),
    board: () => invoke<BoardSeen>(COMMANDS.board),
    onBoard: (cb) => listen<BoardSeen>(EVENTS.board, (e) => cb(e.payload)),
    snapshot: () =>
      invoke<SnapshotOutcome>(COMMANDS.snapshot).catch((e: unknown) => {
        throw asEditError(e);
      }),
    stats: () => invoke<StatsOverview>(STATS_COMMANDS.overview),
    arrange: (teams) => invoke<(Hex | null)[][]>(COMMANDS.arrange, { teams }),
    explore: (terms, levels) => invoke<Explored>(STATS_COMMANDS.explore, { terms, levels }),
    table: (filters, levels) => invoke<Table>(STATS_COMMANDS.table, { filters, levels }),
    fit: (team, unit_id, levels) => invoke<Fit>(STATS_COMMANDS.fit, { team, unit_id, levels }),
    breakdown: (unit_ids, bonus_traits) =>
      invoke<Breakdown | null>(STATS_COMMANDS.breakdown, { unit_ids, bonus_traits }),
    emblemSplit: () => invoke<EmblemSplit[]>(STATS_COMMANDS.emblemSplit),
    statsBuilds: (unit_id, holding) =>
      invoke<Builds | null>(STATS_COMMANDS.builds, { unit_id, holding }),
    finishes: (unit_ids) => invoke<Finish[]>(STATS_COMMANDS.finishes, { unit_ids }),
    onStats: (cb) => listen(STATS_EVENT, () => cb()),
  };
}
