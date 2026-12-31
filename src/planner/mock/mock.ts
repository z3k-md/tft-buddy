// The planner in a plain browser and in the UI's tests: the app's own (wasm.ts), on the fixtures and
// in memory.
import gamedata from '../../../data/gamedata.json';
import plansFixture from '../../../crates/planner/tests/fixtures/plans.json';
import type { CollabStatus, Commands, Events, GameData, Plan } from '../../contract';
import type { Answer, listen } from '../../ipc';
import type { invoke } from '../../perf';
import { plannerBridge, type PlannerBridge } from '../bridge';
import { startPlanner } from './wasm';

export interface MockOptions {
  /** A set pack in place of the bundled one. */
  pack?: unknown;
  /** The three fixture plans if left out; the first is up. */
  plans?: Plan[];
  /** No stats server set. */
  noStats?: boolean;
  /** Unit ids ticked off this match. */
  done?: string[];
}

const NAMES: Record<string, string> = {
  ionic_spark: 'Ionic Spark Jinx',
  akali_kda: 'K/DA Akali',
  both_akalis_baron: 'Akalis + Baron',
};
const PLANS = (plansFixture as { name: string; value: Plan }[])
  .filter((c) => NAMES[c.name])
  .map((c) => ({ ...c.value, name: NAMES[c.name] }));

export function createMockBridge(opts: MockOptions = {}): PlannerBridge {
  const { pack = null, plans = PLANS, noStats = false, done = [] } = opts;
  const planner = startPlanner({ pack, plans, fielded: PLANS[0].units, stats: !noStats });
  for (const unit_id of done) planner('planner_done', { args: { unit_id, done: true } });

  /** What none of it answers. */
  const others: Partial<Commands> = {
    planner_gamedata: () => gamedata as unknown as GameData,
    planner_close: () => undefined,
  };

  const heard = new Map<keyof Events, Set<(payload: never) => void>>();
  const hear: typeof listen = async (event, cb) => {
    const all = heard.get(event) ?? new Set();
    heard.set(event, all.add(cb));
    return () => all.delete(cb);
  };
  const say = <E extends keyof Events>(event: E, payload: Events[E]) =>
    heard.get(event)?.forEach((cb) => cb(structuredClone(payload) as never));

  const ask: typeof invoke = async (command, ...args) => {
    const other = others[command] as
      ((...a: typeof args) => ReturnType<Commands[typeof command]>) | undefined;
    if (other) return structuredClone(other(...args));
    const answer = planner(command, ...args);
    // As the app does, before it answers.
    if (command === 'planner_edit' || command === 'planner_snapshot')
      say('planner://state', (answer as Answer<'planner_edit'>).state);
    if (command === 'planner_done') say('planner://done', answer as string[]);
    if (command === 'planner_collab_pick') say('planner://collab', answer as CollabStatus);
    return answer;
  };
  return plannerBridge(ask, hear);
}
