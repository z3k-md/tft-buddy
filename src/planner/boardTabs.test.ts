// `bun test`. The open boards as the tabs show them.
import { expect, test } from 'bun:test';
import states from '../../crates/planner/tests/fixtures/plan_states.json';
import { nextColor, openBoards, tabBeside } from './boardTabs';
import { FLAG_COLORS, type PlanState, type PlanSummary, type Tab } from './types';

const board = (id: string, saved: boolean, unit_ids: string[]): PlanSummary => ({
  ...(states[0].value.saved[0] as PlanSummary),
  id,
  name: id.toUpperCase(),
  saved,
  unit_ids,
});
const tab = (plan_id: string, color: Tab['color'], lit: boolean): Tab => ({ plan_id, color, lit });
const base = states[0].value as unknown as PlanState;
const state: PlanState = {
  ...base,
  active: { ...base.active, id: 'c' },
  saved: [
    board('a', true, ['DA_Jinx19']),
    board('b', false, ['DA_Lux19']),
    board('c', false, []),
    board('closed', true, ['DA_Jinx19']),
  ],
  tabs: [tab('b', 'green', true), tab('a', 'red', false), tab('c', 'blue', true)],
};

test('the open boards come in tab order, and only an unsaved one with champions is lost', () => {
  expect(openBoards(state).map((b) => [b.name, b.active, b.lit, b.loses])).toEqual([
    ['B', false, true, true],
    ['A', false, false, false],
    ['C', true, true, false],
  ]);
});

test('stepping past the last tab starts over', () => {
  expect(tabBeside(state, 1)).toBe('b');
  expect(tabBeside(state, -1)).toBe('a');
});

test('every colour comes round', () => {
  const seen = FLAG_COLORS.map(nextColor);
  expect([...seen].sort()).toEqual([...FLAG_COLORS].sort());
});
