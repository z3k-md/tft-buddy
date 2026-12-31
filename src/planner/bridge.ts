// What the planner screens ask of Rust, the only writer of plan state (crates/planner/README.md),
// and hear from it; contract.ts says what each command and event is. In a plain browser (`bun run
// vite`, then http://localhost:1430/) mock/mock.ts answers instead.
import type { EditError, Events, Filter, Levels, PlanEdit, Term } from '../contract';
import { errorText } from '../errors';
import { listen } from '../ipc';
import { invoke } from '../perf';

type Hear<E extends keyof Events> = (payload: Events[E]) => void;
export type PlannerBridge = ReturnType<typeof plannerBridge>;

/** A refusal of an edit as an EditError, whatever shape it arrived in. */
export function asEditError(e: unknown): EditError {
  if (e && typeof e === 'object' && 'code' in e && 'message' in e) return e as EditError;
  return { code: 'bad_index', message: errorText(e) };
}

function refused(e: unknown): never {
  throw asEditError(e);
}

/** The bridge to Rust, or to what answers like it. */
export function plannerBridge(ask = invoke, hear = listen) {
  return {
    catalog: () => ask('planner_catalog'),
    gamedata: () => ask('planner_gamedata'),
    onGamedata: (cb: () => void) => hear('gamedata', cb),

    state: () => ask('planner_state'),
    onState: (cb: Hear<'planner://state'>) => hear('planner://state', cb),
    /** Rejects with an EditError; nothing changed then. */
    edit: (expected_revision: number, edit: PlanEdit) =>
      ask('planner_edit', { args: { expected_revision, edit } }).catch(refused),
    /** Where each of these teams would stand as a new board, by its place in the list. */
    arrange: (teams: string[][]) => ask('planner_arrange', { teams }),
    board: () => ask('planner_board'),
    onBoard: (cb: Hear<'planner://board'>) => hear('planner://board', cb),
    /** Rejects with an EditError. */
    snapshot: () => ask('planner_snapshot').catch(refused),

    close: () => ask('planner_close'),
    onOpened: (cb: () => void) => hear('planner://opened', cb),
    onClosed: (cb: () => void) => hear('planner://closed', cb),
    /** Called when the board chord opens the panel. */
    onSnapshot: (cb: () => void) => hear('planner://snapshot', cb),

    collab: () => ask('planner_collab'),
    /** Null goes back to what the game shows. */
    pickCollab: (group: number | null) => ask('planner_collab_pick', { args: { group } }),
    onCollab: (cb: Hear<'planner://collab'>) => hear('planner://collab', cb),
    done: () => ask('planner_done_list'),
    setDone: (unit_id: string, done: boolean) => ask('planner_done', { args: { unit_id, done } }),
    onDone: (cb: Hear<'planner://done'>) => hear('planner://done', cb),

    stats: () => ask('stats_overview'),
    onStats: (cb: () => void) => hear('stats', cb),
    explore: (terms: Term[], levels: Levels | null) => ask('stats_explore', { terms, levels }),
    table: (filters: Filter[], levels: Levels | null) => ask('stats_table', { filters, levels }),
    fit: (team: string[], unit_id: string, levels: Levels | null) =>
      ask('stats_fit', { team, unit_id, levels }),
    breakdown: (unit_ids: string[], bonus_traits: string[]) =>
      ask('stats_breakdown', { unit_ids, bonus_traits }),
    emblemSplit: () => ask('stats_emblem_split'),
    statsBuilds: (unit_id: string, holding: string[]) => ask('stats_builds', { unit_id, holding }),
    /** `group` is empty while the match's Collab group isn't known. */
    finishes: (group: string[]) => ask('stats_finishes', { unit_ids: group }),
  };
}
