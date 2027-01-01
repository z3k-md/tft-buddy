// `bun test`. The harness's Rust side takes every question as the bridge puts it.
import { expect, test } from 'bun:test';
import gamedata from '../../../crates/planner/tests/fixtures/gamedata.set19.json';
import type { GameData } from '../../contract';
import { createMockBridge } from './mock';
import { set19Bridge } from './set19';

const bridge = createMockBridge();
const team = (await bridge.state()).active.units.map((u) => u.unit_id);
const [first] = team;

test('a planner on the frozen set has its game text too', async () => {
  expect(await set19Bridge().gamedata()).toEqual(gamedata as unknown as GameData);
});

test('a team has a hex for each champion', async () => {
  const [hexes] = await bridge.arrange([team]);
  expect(hexes).toHaveLength(team.length);
  expect(hexes).not.toContain(null);
});

test('a champion ticked off is on the list', async () => {
  expect(await bridge.setDone(first, true)).toEqual([first]);
  expect(await bridge.done()).toEqual([first]);
});

test('a Collab group picked is the group', async () => {
  expect((await bridge.pickCollab(1))?.group).toBe(1);
});

test('a Snapshot copies the board in the game, and is undone as an edit is', async () => {
  const bridge = createMockBridge();
  const { active } = await bridge.state();
  await bridge.edit((await bridge.state()).revision, { kind: 'clear' });
  expect(await bridge.board()).toEqual({ units: active.units.length });
  const { state } = await bridge.snapshot();
  expect(state.active.units).toHaveLength(active.units.length);
  const back = await bridge.edit(state.revision, { kind: 'undo' });
  expect(back.state.active.units).toHaveLength(0);
});

test('an edit of an old revision is refused, and says why', async () => {
  const { revision } = await bridge.state();
  await bridge.edit(revision, { kind: 'clear' });
  await expect(bridge.edit(revision, { kind: 'undo' })).rejects.toMatchObject({
    code: 'stale_revision',
  });
});

test('its ranked boards show what each part of the panel draws', async () => {
  const pack = (await bridge.stats()).pack!;
  expect(Object.keys(pack.held_by).length).toBeGreaterThan(30);
  expect((await bridge.statsBuilds('DA_Kayle19', []))?.builds.length).toBeGreaterThan(5);
  expect((await bridge.finishes([])).length).toBeGreaterThan(0);
  expect((await bridge.table([], null)).total.boards).toBeGreaterThan(5000);
  expect((await bridge.emblemSplit()).length).toBeGreaterThan(20);
  const found = await bridge.explore([{ kind: 'trait', id: 'DA_Mosher19', count: 2 }], null);
  expect(found.boards).toBeGreaterThan(200);
  const without = team.filter((id) => id !== 'DA_Lux19');
  expect((await bridge.fit(without, 'DA_Lux19', null)).joins?.games).toBeGreaterThan(50);
  const opened = (await bridge.breakdown(team, []))!;
  expect([opened.units.length, opened.levels.length].every(Boolean)).toBe(true);
});
