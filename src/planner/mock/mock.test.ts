// `bun test`. The harness's Rust side takes every question as the bridge puts it.
import { expect, test } from 'bun:test';
import { createMockBridge } from './mock';

const bridge = createMockBridge();
const team = (await bridge.state()).active.units.map((u) => u.unit_id);

test('the planner answers', async () => {
  expect((await bridge.catalog()).units.length).toBeGreaterThan(50);
  expect((await bridge.arrange([team]))[0]).toHaveLength(team.length);
  expect(await bridge.board()).toEqual({ units: team.length });
  expect(await bridge.setDone(team[0], true)).toEqual([team[0]]);
  expect(await bridge.done()).toEqual([team[0]]);
  expect((await bridge.pickCollab(1))?.group).toBe(1);
  const copied = await bridge.snapshot();
  expect(copied.state.active.units).toHaveLength(team.length);
  const left = await bridge.edit(copied.state.revision, { kind: 'undo' });
  expect(left.state.revision).toBeGreaterThan(copied.state.revision);
  await expect(bridge.edit(0, { kind: 'undo' })).rejects.toMatchObject({ code: 'stale_revision' });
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
