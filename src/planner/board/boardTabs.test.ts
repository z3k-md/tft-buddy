// `bun test`. The open boards as the tabs show them.
import { expect, test } from 'bun:test';
import states from '../../../crates/planner/tests/fixtures/plan_states.json';
import { openBoards, tabBeside } from './boardTabs';
import type { PlanState, PlanSummary, Tab, TeamCodeExport } from '../../contract';

const board = (id: string, saved: boolean, unit_ids: string[]): PlanSummary => ({
  ...(states[0].value.plans[0] as PlanSummary),
  id,
  name: id.toUpperCase(),
  saved,
  unit_ids,
  empty: !unit_ids.length,
});
const tab = (plan_id: string, color: Tab['color'], lit: boolean): Tab => ({
  plan_id,
  color,
  lit,
  browsed: false,
});
const code = (code: string): TeamCodeExport => ({ kind: 'ok', code });
const base = states[0].value as unknown as PlanState;
const state: PlanState = {
  ...base,
  active: { ...base.active, id: 'c' },
  plans: [
    board('a', true, ['DA_Jinx19']),
    board('b', false, ['DA_Lux19']),
    board('c', false, []),
    board('closed', true, ['DA_Jinx19']),
  ],
  tabs: [tab('b', 'green', true), tab('a', 'red', false), tab('c', 'blue', true)],
  team_codes: [code('B'), code('A'), { kind: 'refused', reason: 'empty', missing: [] }],
};

test('the open boards come in tab order, and an unsaved one with champions is lost', () => {
  expect(openBoards(state, true).map((b) => [b.name, b.active, b.lit, b.loses])).toEqual([
    ['B', false, true, true],
    ['A', false, false, false],
    ['C', true, true, false],
  ]);
});

test('no flag is up while the highlights are off', () => {
  expect(openBoards(state, false).map((b) => b.lit)).toEqual([false, false, false]);
});

test('a comp only browsed is no loss', () => {
  const tabs = state.tabs.map((t) => ({ ...t, browsed: t.plan_id === 'b' }));
  expect(openBoards({ ...state, tabs }, true)[0].loses).toBe(false);
});

test('a saved one that was cleared is lost too', () => {
  const plans = state.plans.map((p) => (p.id === 'a' ? { ...p, unit_ids: [], empty: true } : p));
  expect(openBoards({ ...state, plans }, true).map((b) => b.loses)).toEqual([true, true, false]);
});

test('one with only an emblem is neither empty nor blank, and is lost', () => {
  const emblem = { bonus_traits: ['DA_Arcanist19'], empty: false };
  const plans = state.plans.map((p) => (p.id === 'c' ? { ...p, ...emblem } : p));
  const c = openBoards({ ...state, plans }, true)[2];
  expect([c.empty, c.blank, c.loses]).toEqual([false, false, true]);
});

test('each has its own team code, and says when it has no champions', () => {
  expect(
    openBoards(state, true).map((b) => [b.name, b.empty, b.code.kind === 'ok' && b.code.code])
  ).toEqual([
    ['B', false, 'B'],
    ['A', false, 'A'],
    ['C', true, false],
  ]);
});

test('one is blank when it is empty and not saved', () => {
  expect(openBoards(state, true).map((b) => b.blank)).toEqual([false, false, true]);
  const plans = state.plans.map((p) => (p.id === 'a' ? { ...p, unit_ids: [], empty: true } : p));
  expect(openBoards({ ...state, plans }, true).map((b) => b.blank)).toEqual([false, false, true]);
});

test('stepping past the last tab starts over', () => {
  expect(tabBeside(state, 1)).toBe('b');
  expect(tabBeside(state, -1)).toBe('a');
});
