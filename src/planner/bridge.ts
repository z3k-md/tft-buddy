// What the planner screens ask of Rust, the only writer of plan state (crates/planner/README.md),
// and hear from it; contract.ts says what each command and event is. mock.ts stands in for it in a
// plain browser (`bun run vite`, then http://localhost:1430/), in memory, so every screen can be
// used without the app.
import type { EditError, Events, Filter, Levels, PlanEdit, Term } from '../contract';
import { errorText } from '../errors';
import { listen } from '../ipc';
import { invoke } from '../perf';

type Hear<E extends keyof Events> = (payload: Events[E]) => void;
export type PlannerBridge = ReturnType<typeof tauriBridge>;

/** A refusal of an edit as an EditError, whatever shape it arrived in. */
export function asEditError(e: unknown): EditError {
  if (e && typeof e === 'object' && 'code' in e && 'message' in e) return e as EditError;
  return { code: 'bad_index', message: errorText(e) };
}

function refused(e: unknown): never {
  throw asEditError(e);
}

export function tauriBridge() {
  return {
    catalog: () => invoke('planner_catalog'),
    gamedata: () => invoke('planner_gamedata'),
    onGamedata: (cb: () => void) => listen('gamedata', cb),

    state: () => invoke('planner_state'),
    onState: (cb: Hear<'planner://state'>) => listen('planner://state', cb),
    /** Rejects with an EditError; nothing changed then. */
    edit: (expected_revision: number, edit: PlanEdit) =>
      invoke('planner_edit', { args: { expected_revision, edit } }).catch(refused),
    /** Where each of these teams would stand as a new board, by its place in the list. */
    arrange: (teams: string[][]) => invoke('planner_arrange', { teams }),
    board: () => invoke('planner_board'),
    onBoard: (cb: Hear<'planner://board'>) => listen('planner://board', cb),
    /** Rejects with an EditError. */
    snapshot: () => invoke('planner_snapshot').catch(refused),

    close: () => invoke('planner_close'),
    onOpened: (cb: () => void) => listen('planner://opened', cb),
    onClosed: (cb: () => void) => listen('planner://closed', cb),
    /** Called when the board chord opens the panel. */
    onSnapshot: (cb: () => void) => listen('planner://snapshot', cb),

    collab: () => invoke('planner_collab'),
    /** Null goes back to what the game shows. */
    pickCollab: (group: number | null) => invoke('planner_collab_pick', { args: { group } }),
    onCollab: (cb: Hear<'planner://collab'>) => listen('planner://collab', cb),
    done: () => invoke('planner_done_list'),
    setDone: (unit_id: string, done: boolean) =>
      invoke('planner_done', { args: { unit_id, done } }),
    onDone: (cb: Hear<'planner://done'>) => listen('planner://done', cb),

    stats: () => invoke('stats_overview'),
    onStats: (cb: () => void) => listen('stats', cb),
    explore: (terms: Term[], levels: Levels | null) => invoke('stats_explore', { terms, levels }),
    table: (filters: Filter[], levels: Levels | null) => invoke('stats_table', { filters, levels }),
    fit: (team: string[], unit_id: string, levels: Levels | null) =>
      invoke('stats_fit', { team, unit_id, levels }),
    breakdown: (unit_ids: string[], bonus_traits: string[]) =>
      invoke('stats_breakdown', { unit_ids, bonus_traits }),
    emblemSplit: () => invoke('stats_emblem_split'),
    statsBuilds: (unit_id: string, holding: string[]) =>
      invoke('stats_builds', { unit_id, holding }),
    /** `group` is empty while the match's Collab group isn't known. */
    finishes: (group: string[]) => invoke('stats_finishes', { unit_ids: group }),
  };
}
