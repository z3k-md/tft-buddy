// `bun test`. What the planner's actions do to the plans, and what each tells the player.
import { describe, expect, test } from 'bun:test';
import pack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { mountSetup, pending, settled } from '../testing';
import type { PlannerBridge } from './bridge';
import { createMockBridge } from './mock';
import type { ToastKind } from './notices';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { SnapshotOutcome } from './types';
import { usePlanActions } from './usePlanActions';
import { usePlanner } from './usePlanner';

const catalog = catalogFromSetpack(pack as SetPackJson);
const JINX = 'DA_Jinx19';
const LUX = 'DA_Lux19';

async function setup(change: Partial<PlannerBridge> = {}) {
  const bridge = { ...createMockBridge({ catalog }), ...change };
  const said: [string, ToastKind][] = [];
  const { planner, actions } = mountSetup(() => {
    const planner = usePlanner(bridge, (e) => said.push([e.code, 'error']));
    return { planner, actions: usePlanActions(planner, (...note) => said.push(note)) };
  }).result;
  await settled();
  const ids = () => planner.state.value!.active.units.map((u) => u.unit_id);
  return { planner, actions, said, ids, bridge };
}

describe('usePlanActions', () => {
  test('two quick presses take off the last two units', async () => {
    const { actions, ids } = await setup();
    const before = ids();
    actions.removeLast();
    actions.removeLast();
    await settled();
    expect(ids()).toEqual(before.slice(0, -2));
  });

  test('taking off the last unit of an empty board leaves what is still on its way', async () => {
    const { actions, ids } = await setup();
    await actions.newPlan();
    actions.addUnit(JINX);
    actions.removeLast();
    await settled();
    expect(ids()).toEqual([JINX]);
  });

  test('taking off a champion takes its last copy, and nothing once it has none', async () => {
    const { actions, ids, said } = await setup();
    await actions.newPlan();
    [JINX, LUX, JINX].forEach((id) => actions.addUnit(id));
    await settled();
    actions.removeCopy(JINX);
    await settled();
    expect(ids()).toEqual([JINX, LUX]);
    actions.removeCopy(JINX);
    actions.removeCopy(JINX);
    await settled();
    expect(ids()).toEqual([LUX]);
    expect(said).toEqual([]);
  });

  test('undo says when there is nothing left to undo', async () => {
    const { actions, said, ids } = await setup();
    const before = ids();
    actions.undo();
    expect(said).toEqual([['Nothing to undo', 'info']]);
    actions.addUnit(LUX);
    await settled();
    actions.undo();
    await settled();
    expect(ids()).toEqual(before);
    expect(said).toHaveLength(1);
  });

  test('a comp is added once: again, it opens the plan with the same board', async () => {
    const { planner, actions, said, ids } = await setup();
    const board = { unit_ids: [LUX, JINX, 'gone from the set'], bonus_traits: [] };
    expect(await actions.addComp({ name: 'Duo' }, board)).toBe(true);
    const added = planner.state.value!.active.id;
    expect(ids().sort()).toEqual([JINX, LUX]);
    await actions.newPlan();
    actions.addUnit(LUX);
    await settled();
    expect(await actions.addComp({ name: 'Duo' }, board)).toBe(true);
    expect(planner.state.value!.active.id).toBe(added);
    expect(said).toEqual([
      ['Added Duo · 1 not in this set', 'ok'],
      ['Opened “Duo”, which has the same board', 'info'],
    ]);
  });

  test('a comp with no board, or no known champion, opens nothing', async () => {
    const { actions, said } = await setup();
    expect(await actions.addComp({ name: 'Duo' }, null)).toBe(false);
    expect(await actions.addComp({ name: 'Duo' }, { unit_ids: ['gone'], bonus_traits: [] })).toBe(
      false
    );
    expect(said).toEqual([['no_known_units', 'error']]);
  });

  test('a team code that can’t be made says why; one that can’t be copied is shown', async () => {
    const { planner, actions, said } = await setup();
    // No clipboard here.
    await actions.copyCode();
    const code = planner.state.value!.team_code as { code: string };
    expect(said).toEqual([[code.code, 'info']]);
    await actions.newPlan();
    await actions.copyCode();
    expect(said.at(-1)).toEqual(['Add units to get a team code', 'error']);
  });

  test('a snapshot runs one at a time, and says when the board was still changing', async () => {
    const board = pending<SnapshotOutcome>();
    const { planner, actions, said } = await setup({ snapshot: () => board.promise });
    const taken = actions.takeSnapshot();
    expect(taken).not.toBeNull();
    expect(actions.takeSnapshot()).toBeNull();
    const state = planner.state.value!;
    board.resolve({ state, added: 1, unread: 0, extra: 0, round: null, changing: true });
    await taken;
    expect(said).toEqual([['Copied 1 unit · board was still changing', 'info']]);
    expect(actions.takeSnapshot()).not.toBeNull();
  });

  test('a refused snapshot can be tried again', async () => {
    const { actions, said } = await setup({
      snapshot: () => Promise.reject(new Error('no board')),
    });
    await actions.takeSnapshot();
    expect(said).toHaveLength(1);
    expect(actions.reading.value).toBe(false);
    expect(actions.takeSnapshot()).not.toBeNull();
  });
});
