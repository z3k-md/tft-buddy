// `bun test`. What the keys and the clicks over the boards do to the search, the list of comps and
// the plans.
import { expect, test } from 'bun:test';
import { computed } from 'vue';
import { createMarksSwitch } from '../marks';
import { mountSetup, settled } from '../testing';
import type { ScreenKey } from './keys';
import { set19Bridge } from './mock/set19';
import { useCompList } from './finder/compList';
import { useFinder } from './finder/finder';
import { useBoardScreen } from './screens';
import { useStats } from './stats';
import { termName } from './rules/terms';
import { usePlanActions } from './usePlanActions';
import { usePlanner } from './usePlanner';

async function setup() {
  const bridge = set19Bridge();
  const said: string[] = [];
  let closed = 0;
  const { result } = mountSetup(() => {
    const planner = usePlanner(bridge, () => undefined);
    const { index, state } = planner;
    const toast = (text: string) => void said.push(text);
    const actions = usePlanActions(
      planner,
      toast,
      createMarksSwitch(async (on) => on)
    );
    const { pack } = useStats(bridge);
    const finder = useFinder({ index, bridge, pack });
    const plans = computed(() => state.value?.plans ?? []);
    const comps = useCompList({ index, bridge, pack, plans, finder });
    const close = () => void closed++;
    const screen = useBoardScreen({ index, pack, finder, comps, actions, toast, close });
    return { planner, actions, finder, comps, screen };
  });
  await settled();
  const { planner, actions, finder, screen } = result;
  await actions.newPlan();
  const index = planner.index.value!;
  return {
    ...result,
    said,
    closed: () => closed,
    async type(text: string) {
      finder.text.value = text;
      await settled();
    },
    async press(...keys: ScreenKey[]) {
      for (const key of keys) screen.keys[key]();
      await settled();
    },
    team: () => planner.state.value!.active.units.map((u) => index.nameOf(u.unit_id)),
    terms: () => finder.terms.value.map((t) => termName(index, t)),
  };
}

test('Enter puts the match on the board and clears the search; Shift+Enter keeps it', async () => {
  const { finder, type, press, team } = await setup();
  await type('lux');
  await press('enterMore');
  expect([team(), finder.text.value]).toEqual([['Lux'], 'lux']);
  await press('enter');
  expect([team(), finder.text.value]).toEqual([['Lux', 'Lux'], '']);
});

test('an emblem goes on the board as its trait, and a trait is searched for', async () => {
  const { planner, type, press, team, terms } = await setup();
  await type('prodigy emblem');
  await press('enter');
  expect(planner.state.value!.active.bonus_traits).toEqual(['DA_Prodigy19']);
  await type('prodigy');
  await press('enter');
  expect([team(), terms()]).toEqual([[], ['2 Prodigy']]);
});

test('of two champions with one name, Enter asks for a pick first', async () => {
  const { finder, type, press, team, said } = await setup();
  await type('akali');
  await press('enter');
  expect([team(), said, finder.text.value]).toEqual([[], ['Two Akalis: ↓ to pick one'], 'akali']);
  await press('down', 'enter');
  expect(team()).toHaveLength(1);
});

test('↓ goes through the matches, then the comps, and Enter opens the comp it is on', async () => {
  const { planner, finder, comps, type, press } = await setup();
  await type('kayle');
  const matches = finder.hits.value.length;
  await press(...Array<ScreenKey>(matches).fill('down'));
  const row = comps.marked.value!;
  expect(row).not.toBeNull();
  await press('down', 'up');
  expect(comps.marked.value).toEqual(row);
  await press('enter');
  const name = 'board' in row ? row.board.name : row.comp.name;
  expect(planner.state.value!.active.name).toBe(name);
  // Another search is for its own matches.
  await type('lux');
  expect(comps.marked.value).toBeNull();
});

test('a trait asked for is searched, and a champion’s own trait asks for that champion', async () => {
  const { finder, screen, terms } = await setup();
  screen.askTrait('DA_Prodigy19', 2);
  expect([terms(), finder.tab.value]).toEqual([['2 Prodigy'], 'champions']);
  screen.askTrait('DA_Gwen19_UniqueTrait', 1);
  expect([terms(), finder.tab.value]).toEqual([['Gwen'], 'items']);
});

test('Backspace takes off the last term, then the last champion; Esc clears, then closes', async () => {
  const { type, press, team, terms, closed } = await setup();
  await type('lux');
  await press('enter');
  await type('kayle');
  await press('filter', 'erase');
  expect([terms(), team()]).toEqual([[], ['Lux']]);
  await press('erase');
  expect(team()).toEqual([]);
  await type('kayle');
  await press('back');
  expect(closed()).toBe(0);
  await press('back');
  expect(closed()).toBe(1);
});
