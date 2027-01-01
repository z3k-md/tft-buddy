// `bun test`. The edit protocol: edits run one at a time, an edit aimed at a unit by index goes
// against the revision the user saw, and the others retry once on a fresh state.
import { describe, expect, test } from 'bun:test';
import { mountSetup, pending, settled } from '../testing';
import type { PlannerBridge } from './bridge';
import statuses from '../../crates/planner/tests/fixtures/collab_statuses.json';
import gamedata from '../../crates/planner/tests/fixtures/gamedata.set19.json';
import type { BoardSeen, CollabStatus, EditError, GameData, PlanState } from '../contract';
import { set19Bridge } from './mock/set19';
import { usePlanner } from './usePlanner';

const status = (name: string) =>
  (statuses as { name: string; value: CollabStatus }[]).find((c) => c.name === name)!.value;

/** usePlanner over a mock; `broadcasts: false` drops the state events it sends. */
async function setup(
  opts: {
    broadcasts?: boolean;
    state?: (mock: PlannerBridge) => Promise<PlanState>;
  } & Partial<Pick<PlannerBridge, 'snapshot' | 'collab' | 'pickCollab' | 'onBoard'>> = {}
) {
  const mock = set19Bridge();
  let push: ((s: PlanState) => void) | null = null;
  const bridge: PlannerBridge = {
    ...mock,
    ...opts,
    state: () => (opts.state ? opts.state(mock) : mock.state()),
    onState: async (cb) => {
      push = cb;
      return opts.broadcasts === false ? () => undefined : mock.onState(cb);
    },
  };
  const errors: EditError[] = [];
  const p = mountSetup(() => usePlanner(bridge, (e) => errors.push(e))).result;
  await settled();
  const first = p.state.value!;
  return { mock, p, errors, first, push: (s: PlanState) => push!(s) };
}

describe('usePlanner', () => {
  test('a second edit by the same index is refused as stale, not applied to the next unit', async () => {
    const { p, errors, first } = await setup();
    const before = first.active.units.length;
    expect(before).toBeGreaterThan(1);
    const a = p.send({ kind: 'remove', index: 0 });
    const b = p.send({ kind: 'remove', index: 0 });
    expect(await a).not.toBeNull();
    expect(await b).toBeNull();
    expect(errors.map((e) => e.code)).toEqual(['stale_revision']);
    expect(p.state.value!.active.units.length).toBe(before - 1);
  });

  test('the state read after a stale edit never replaces a newer one', async () => {
    let stall: (() => Promise<void>) | null = null;
    const { mock, p, errors, first, push } = await setup({
      broadcasts: false,
      state: async (mock) => {
        const read = await mock.state();
        await stall?.();
        return read;
      },
    });
    // Another screen removes a unit; this one never hears of it, so its next index edit is stale.
    await mock.edit(first.revision, { kind: 'remove', index: 0 });
    // While the stale edit reads the state back, a newer edit lands and its event arrives first.
    stall = async () => {
      stall = null;
      push((await mock.edit(first.revision + 1, { kind: 'remove', index: 0 })).state);
    };
    expect(await p.send({ kind: 'remove', index: 0 })).toBeNull();
    expect(errors.map((e) => e.code)).toEqual(['stale_revision']);
    expect(p.state.value!.revision).toBe(first.revision + 2);
  });

  test('an add made against a state changed elsewhere retries and lands', async () => {
    const { mock, p, errors, first } = await setup({ broadcasts: false });
    // Another screen removes a unit; this one never hears of it.
    await mock.edit(first.revision, { kind: 'remove', index: 0 });
    expect(p.state.value!.revision).toBe(first.revision);
    const out = await p.send({ kind: 'add', unit_id: 'DA_Jinx19', hex: null });
    expect(out).not.toBeNull();
    expect(errors).toEqual([]);
    expect(out!.state.revision).toBe(first.revision + 2);
    expect(out!.state.active.units.length).toBe(first.active.units.length);
    expect(out!.state.active.units.at(-1)!.unit_id).toBe('DA_Jinx19');
  });

  test('an edit that takes something away is refused when the plan changed elsewhere', async () => {
    const { mock, p, errors, first } = await setup({ broadcasts: false });
    await mock.edit(first.revision, { kind: 'remove', index: 0 });
    expect(await p.send({ kind: 'clear' })).toBeNull();
    expect(errors.map((e) => e.code)).toEqual(['stale_revision']);
    expect(p.state.value!.active.units).toHaveLength(first.active.units.length - 1);
  });

  test('an add queued behind a board change lands on the changed board', async () => {
    const { p, errors, first } = await setup();
    const a = p.send({ kind: 'remove', index: 0 });
    const b = p.send({ kind: 'add', unit_id: 'DA_Jinx19', hex: null });
    await a;
    const out = await b;
    expect(errors).toEqual([]);
    expect(out!.state.revision).toBe(first.revision + 2);
    expect(out!.state.active.units.length).toBe(first.active.units.length);
  });

  test('a worked-out edit is computed against the state it runs on', async () => {
    const { p, errors, first } = await setup();
    const seen: number[] = [];
    void p.send({ kind: 'remove', index: 0 });
    const out = await p.send((s) => {
      seen.push(s.revision);
      return { kind: 'remove', index: s.active.units.length - 1 };
    });
    expect(errors).toEqual([]);
    expect(seen).toEqual([first.revision + 1]);
    expect(out!.state.active.units.length).toBe(first.active.units.length - 2);
    expect(out!.state.active.units).toEqual(first.active.units.slice(1, -1));
  });

  test('a worked-out edit that finds nothing to do sends nothing', async () => {
    const { p, first } = await setup();
    expect(await p.send(() => null)).toBeNull();
    expect(p.state.value!.revision).toBe(first.revision);
  });

  test('a broadcast older than the state shown is ignored', async () => {
    const { p, first, push } = await setup({ broadcasts: false });
    const out = await p.send({ kind: 'remove', index: 0 });
    expect(p.state.value!.revision).toBe(first.revision + 1);
    push(first);
    expect(p.state.value).toBe(out!.state);
  });
});

describe('usePlanner and ticks', () => {
  test('a champion ticked off in the shop shows, and can be marked again', async () => {
    const { p, mock } = await setup();
    expect([...p.done.value]).toEqual([]);
    // Ticked on its card: the list arrives as an event.
    await mock.setDone('DA_Jinx19', true);
    expect([...p.done.value]).toEqual(['DA_Jinx19']);
    await p.setDone('DA_Jinx19', false);
    expect([...p.done.value]).toEqual([]);
  });
});

describe('usePlanner and Collab', () => {
  test('a picked group carries Collab in the index; dropping the pick takes it away', async () => {
    const fresh = status('fresh');
    const { p } = await setup({
      collab: async () => fresh,
      pickCollab: async (group) => ({ ...fresh, group, picked: group }),
    });
    expect(p.index.value!.unit('DA_Camille19')!.traits).not.toContain('DA_Collab19');
    await p.pickCollab(1);
    expect(p.collab.value!.group).toBe(1);
    expect(p.index.value!.unit('DA_Camille19')!.traits).toContain('DA_Collab19');
    expect(p.index.value!.trait('DA_Collab19')!.lobby_dependent).toBe(false);
    await p.pickCollab(null);
    expect(p.index.value!.unit('DA_Camille19')!.traits).not.toContain('DA_Collab19');
  });
});

describe('snapshot', () => {
  test('takes the plan over in turn with the edits, and undoes in one step', async () => {
    const { p, errors, first } = await setup();
    const played = p.send({ kind: 'add', unit_id: first.active.units[0].unit_id, hex: null });
    const out = await p.snapshot();
    expect(await played).not.toBeNull();
    expect(errors).toEqual([]);
    expect(out!.state.active.name).toBe('New board');
    expect(out!.added).toBe(p.state.value!.active.units.length);
    await p.send({ kind: 'undo' });
    expect(p.state.value!.active.units).toEqual([]);
  });

  test('a refusal is told and changes nothing', async () => {
    const why: EditError = { code: 'no_known_units', message: 'No board seen yet this match' };
    const { p, errors, first } = await setup({ snapshot: () => Promise.reject(why) });
    expect(await p.snapshot()).toBeNull();
    expect(errors).toEqual([why]);
    expect(p.state.value).toBe(first);
  });
});

test('what changes before the screen hears of changes is in what it then asks for', async () => {
  const mock = set19Bridge();
  const listening = pending<void>();
  /** Only once it's listening does an event come through. */
  const late =
    <A extends unknown[]>(on: (...args: A) => Promise<() => void>) =>
    async (...args: A) => {
      await listening.promise;
      return on(...args);
    };
  const bridge: PlannerBridge = {
    ...mock,
    onState: late(mock.onState),
    onDone: late(mock.onDone),
    onCollab: late(mock.onCollab),
  };
  const { result: p } = mountSetup(() => usePlanner(bridge, () => undefined));
  await settled();
  const { revision } = (
    await mock.edit((await mock.state()).revision, { kind: 'remove', index: 0 })
  ).state;
  await mock.setDone('DA_Jinx19', true);
  await mock.pickCollab(1);
  listening.resolve();
  await settled();
  expect(p.state.value?.revision).toBe(revision);
  expect([...p.done.value]).toEqual(['DA_Jinx19']);
  expect(p.collab.value?.group).toBe(1);
});

describe('answers that come out of order', () => {
  /** usePlanner over a bridge whose answers wait to be settled, and its events. */
  async function setup() {
    const mock = set19Bridge();
    const asked = {
      state: pending<PlanState>(),
      gamedata: [] as ReturnType<typeof pending<GameData | null>>[],
      collab: pending<CollabStatus | null>(),
      done: pending<string[]>(),
      board: pending<BoardSeen>(),
    };
    const events: Record<string, (payload?: unknown) => void> = {};
    const on = (name: string) => async (cb: (payload: never) => void) => {
      events[name] = cb as (payload?: unknown) => void;
      return () => undefined;
    };
    const bridge: PlannerBridge = {
      ...mock,
      state: () => asked.state.promise,
      gamedata: () => {
        asked.gamedata.push(pending());
        return asked.gamedata.at(-1)!.promise;
      },
      collab: () => asked.collab.promise,
      done: () => asked.done.promise,
      board: () => asked.board.promise,
      onState: on('state'),
      onGamedata: on('gamedata'),
      onCollab: on('collab'),
      onDone: on('done'),
      onBoard: on('board'),
    };
    const p = mountSetup(() => usePlanner(bridge, () => undefined)).result;
    await settled();
    return { mock, p, asked, events };
  }

  test('a planner that can’t load says why', async () => {
    const { p, asked } = await setup();
    asked.state.reject(new Error('no plans'));
    await settled();
    expect(p.loadError.value).toContain('no plans');
  });

  test('the first state is dropped when a newer one was sent before it', async () => {
    const { mock, p, asked, events } = await setup();
    const first = await mock.state();
    const newer = { ...first, revision: first.revision + 1 };
    events.state(newer);
    asked.state.resolve(first);
    await settled();
    expect(p.index.value).not.toBeNull();
    expect(p.state.value).toBe(newer);
  });

  test('within a revision a failed write shows, and the same state again changes nothing', async () => {
    const { mock, p, events } = await setup();
    const first = await mock.state();
    events.state(first);
    events.state({ ...first });
    expect(p.state.value).toBe(first);
    events.state({ ...first, dirty: true, error: 'disk full' });
    expect(p.state.value!.error).toBe('disk full');
  });

  test('the first game text is dropped when newer text came before it', async () => {
    const { p, asked, events } = await setup();
    events.gamedata();
    asked.gamedata[1].resolve(gamedata as unknown as GameData);
    await settled();
    const newer = p.text.value;
    expect(newer).not.toBeNull();
    asked.gamedata[0].resolve(null);
    await settled();
    expect(p.text.value).toBe(newer);
  });

  test("an answer asked for before an event doesn't undo it", async () => {
    const { p, asked, events } = await setup();
    events.collab(status('settled'));
    events.done(['DA_Jinx19']);
    events.board({ units: 7 });
    asked.collab.resolve(status('fresh'));
    asked.done.resolve([]);
    asked.board.resolve({ units: 0 });
    await settled();
    expect(p.collab.value).toEqual(status('settled'));
    expect([...p.done.value]).toEqual(['DA_Jinx19']);
    expect(p.board.value).toEqual({ units: 7 });
  });

  test('with no event, the answers show', async () => {
    const { p, asked } = await setup();
    asked.collab.resolve(status('narrowing'));
    asked.done.resolve(['DA_Lux19']);
    asked.board.resolve({ units: 3 });
    await settled();
    expect(p.collab.value).toEqual(status('narrowing'));
    expect([...p.done.value]).toEqual(['DA_Lux19']);
    expect(p.board.value).toEqual({ units: 3 });
  });
});

test('a snapshot says whom the player has, until the match is over', async () => {
  let seen: ((b: BoardSeen) => void) | null = null;
  const { p } = await setup({
    onBoard: async (cb) => {
      seen = cb;
      return () => undefined;
    },
  });
  const out = await p.snapshot();
  expect([...p.held.value]).toEqual(out!.held.map((h) => [h.unit_id, h.star]));
  expect(p.held.value.get('DA_Neeko19')).toBe(2);
  seen!({ units: 8 });
  expect(p.held.value.size).toBeGreaterThan(0);
  seen!({ units: 0 });
  expect(p.held.value.size).toBe(0);
});
