// `bun test`. What the planner's actions do to the plans, and what each tells the player.
import { describe, expect, test } from 'bun:test';
import { createMarksSwitch } from '../marks';
import { mountSetup, pending, settled } from '../testing';
import type { PlannerBridge } from './bridge';
import type { ToastKind } from './notices';
import { set19Bridge } from './mock/set19';
import type { PlanEdit, SnapshotOutcome } from '../contract';
import { usePlanActions } from './usePlanActions';
import { usePlanner } from './usePlanner';

const JINX = 'DA_Jinx19';
const LUX = 'DA_Lux19';

async function setup(change: Partial<PlannerBridge> = {}) {
  const bridge = { ...set19Bridge(), ...change };
  const said: [string, ToastKind][] = [];
  const marksSwitch = createMarksSwitch(async (on) => on);
  const { planner, actions } = mountSetup(() => {
    const planner = usePlanner(bridge, (e) => said.push([e.code, 'error']));
    return { planner, actions: usePlanActions(planner, (...note) => said.push(note), marksSwitch) };
  }).result;
  await settled();
  const ids = () => planner.state.value!.active.units.map((u) => u.unit_id);
  return { planner, actions, said, ids, bridge, marksSwitch };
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
    await settled();
    expect(said).toEqual([['Nothing to undo', 'info']]);
    // Pressed before the add is through, it still takes it back.
    actions.addUnit(LUX);
    actions.undo();
    await settled();
    expect(ids()).toEqual(before);
    expect(said).toHaveLength(1);
  });

  test('of two plans opened in a hurry the last one stays, even when it was open before', async () => {
    const { planner, actions } = await setup();
    const { active, plans } = planner.state.value!;
    const other = plans.find((p) => p.id !== active.id)!;
    void actions.loadPlan(other.id);
    await actions.loadPlan(active.id);
    expect(planner.state.value!.active.id).toBe(active.id);
  });

  test('two quick steps along the tabs are two tabs', async () => {
    const { planner, actions } = await setup();
    for (const unit_ids of [[JINX], [LUX], [JINX, LUX]])
      await actions.holdBoard('Another', { unit_ids, bonus_traits: [] });
    const at = () => {
      const { tabs, active } = planner.state.value!;
      return tabs.findIndex((t) => t.plan_id === active.id);
    };
    const last = planner.state.value!.tabs.length - 1;
    expect(at()).toBe(last);
    void actions.stepBoard(-1);
    await actions.stepBoard(-1);
    expect(at()).toBe(last - 2);
  });

  test('a comp clicked is picked, though it was up already, and a tab is only looked at', async () => {
    const edits: PlanEdit[] = [];
    const bridge = set19Bridge();
    const { planner, actions } = await setup({
      ...bridge,
      edit: (revision, edit) => {
        edits.push(edit);
        return bridge.edit(revision, edit);
      },
    });
    await actions.holdBoard('Duo', { unit_ids: [LUX, JINX], bonus_traits: [] });
    const { active, tabs } = planner.state.value!;
    const plan_id = active.id;
    edits.length = 0;
    await actions.browseComp('Duo', { unit_ids: [LUX, JINX], bonus_traits: [] });
    await actions.pickPlan(plan_id);
    await actions.loadPlan(plan_id);
    await actions.loadPlan(tabs[0].plan_id);
    expect(edits).toEqual([
      { kind: 'load', plan_id, picked: true },
      { kind: 'load', plan_id, picked: true },
      { kind: 'load', plan_id: tabs[0].plan_id, picked: false },
    ]);
  });

  test('a comp added twice in a hurry makes one plan', async () => {
    const { planner, actions } = await setup();
    const before = planner.state.value!.plans.length;
    const board = { unit_ids: [LUX, JINX], bonus_traits: [] };
    void actions.browseComp('Duo', board);
    expect(await actions.browseComp('Duo', board)).toBe(true);
    expect(planner.state.value!.plans).toHaveLength(before + 1);
  });

  test('Clear pressed while a snapshot is read empties the board it brings, not the saved plan', async () => {
    const { planner, actions, ids } = await setup();
    const { active } = planner.state.value!;
    void actions.takeSnapshot();
    void actions.edit({ kind: 'clear' });
    await settled();
    expect(planner.state.value!.active.id).not.toBe(active.id);
    expect(ids()).toEqual([]);
    await actions.loadPlan(active.id);
    expect(ids()).toEqual(active.units.map((u) => u.unit_id));
  });

  test('a comp is added once: again, it opens the plan with the same board', async () => {
    const { planner, actions, said, ids } = await setup();
    const board = { unit_ids: [LUX, JINX, 'gone from the set'], bonus_traits: [] };
    expect(await actions.browseComp('Duo', board)).toBe(true);
    const added = planner.state.value!.active.id;
    expect(ids().sort()).toEqual([JINX, LUX]);
    await actions.newPlan();
    actions.addUnit(LUX);
    await settled();
    // Its own name says enough.
    expect(await actions.browseComp('Duo', board)).toBe(true);
    expect(planner.state.value!.active.id).toBe(added);
    await actions.newPlan();
    expect(await actions.browseComp('Pair', board)).toBe(true);
    expect(planner.state.value!.active.id).toBe(added);
    expect(said).toEqual([
      ['Added Duo · 1 not in this set', 'info'],
      ['Opened “Duo”, which has the same board', 'info'],
    ]);
  });

  test('comps browsed share a tab, and one that has a plan opens it', async () => {
    const { planner, actions } = await setup();
    await actions.holdBoard('Mine', { unit_ids: [JINX, LUX], bonus_traits: [] });
    const mine = planner.state.value!.active.id;
    const tabs = planner.state.value!.tabs.length;
    await actions.browseComp('A', { unit_ids: [LUX], bonus_traits: [] });
    await actions.browseComp('B', { unit_ids: [JINX], bonus_traits: [] });
    expect(planner.state.value!.active.name).toBe('B');
    expect(planner.state.value!.tabs).toHaveLength(tabs + 1);
    await actions.browseComp('C', { unit_ids: [LUX, JINX], bonus_traits: [] });
    expect(planner.state.value!.active.id).toBe(mine);
  });

  test('a comp with no known champion opens nothing', async () => {
    const { actions, said } = await setup();
    expect(await actions.browseComp('Duo', { unit_ids: ['gone'], bonus_traits: [] })).toBe(false);
    expect(said).toEqual([['no_known_units', 'error']]);
  });

  test('a team code that can’t be made says why; one that can’t be copied is shown', async () => {
    const { planner, actions, said } = await setup();
    // No clipboard here.
    const code = { kind: 'ok', code: '02' } as const;
    await actions.copyCode(code);
    expect(said).toEqual([[code.code, 'info']]);
    await actions.newPlan();
    await actions.copyCode(planner.state.value!.team_codes.at(-1)!);
    expect(said.at(-1)).toEqual(['Add units to get a team code', 'error']);
  });

  test('a snapshot runs one at a time, and says when the board was still changing', async () => {
    const board = pending<SnapshotOutcome>();
    const { planner, actions, said } = await setup({ snapshot: () => board.promise });
    const taken = actions.takeSnapshot();
    expect(taken).not.toBeNull();
    expect(actions.takeSnapshot()).toBeNull();
    const state = planner.state.value!;
    board.resolve({
      state,
      added: 1,
      unread: 0,
      extra: 0,
      round: null,
      changing: true,
      emblems_read: true,
      held: [],
    });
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

  test('a route held opens beside the board it is from, and the shop marks both', async () => {
    const { planner, actions } = await setup();
    const from = planner.state.value!.active.id;
    await actions.holdBoard('Smeech', { unit_ids: [JINX, LUX], bonus_traits: [] });
    const { active, tabs } = planner.state.value!;
    expect(active.name).toBe('Smeech');
    expect(
      tabs
        .filter((t) => t.lit)
        .map((t) => t.plan_id)
        .sort()
    ).toEqual([from, active.id].sort());
  });

  test('a flag goes out and up whichever board is up', async () => {
    const { planner, actions } = await setup();
    const lit = () => planner.state.value!.tabs.filter((t) => t.lit).map((t) => t.plan_id);
    const up = planner.state.value!.active.id;
    expect(lit()).toEqual([up]);
    await actions.flipFlag(up);
    expect(lit()).toEqual([]);
    await actions.flipFlag(up);
    expect(lit()).toEqual([up]);
  });

  test('while the shop marks are off, a flag turns them on for its board alone', async () => {
    const { planner, actions, marksSwitch } = await setup();
    const first = planner.state.value!.active.id;
    await actions.browseComp('Other', { unit_ids: [JINX, LUX], bonus_traits: [] });
    await marksSwitch.set(false);
    await actions.flipFlag(first);
    expect(marksSwitch.on.value).toBe(true);
    const { tabs } = planner.state.value!;
    expect(tabs.filter((t) => t.lit).map((t) => t.plan_id)).toEqual([first]);
  });

  test('while the shop marks are off, Hold turns them on for the two boards', async () => {
    const { planner, actions, marksSwitch } = await setup();
    await actions.browseComp('Other', { unit_ids: [JINX], bonus_traits: [] });
    const from = planner.state.value!.active.id;
    await marksSwitch.set(false);
    await actions.holdBoard('Sona', { unit_ids: [JINX, LUX], bonus_traits: [] });
    expect(marksSwitch.on.value).toBe(true);
    const { active, tabs } = planner.state.value!;
    expect(tabs.filter((t) => t.lit).map((t) => t.plan_id)).toEqual([from, active.id]);
  });

  test('a board held from an empty one is marked, whatever was before', async () => {
    const { planner, actions, said } = await setup();
    const first = planner.state.value!.active.id;
    await actions.browseComp('Other', { unit_ids: [JINX], bonus_traits: [] });
    const other = planner.state.value!.active.id;
    await actions.newPlan();
    await actions.holdBoard('Sona', { unit_ids: [JINX, LUX], bonus_traits: [] });
    const { active, tabs } = planner.state.value!;
    expect(active.name).toBe('Sona');
    expect(tabs.filter((t) => t.lit).map((t) => t.plan_id)).toEqual([other, active.id]);
    expect(tabs[0]).toMatchObject({ plan_id: first, lit: false });
    expect(said).toEqual([]);
  });
});
