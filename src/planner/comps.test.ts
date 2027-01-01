// `bun test`. The rules about comps, on those of a real pack.
import { expect, test } from 'bun:test';
import pack from '../../crates/link/tests/fixtures/stats.json';
import type { PlanSummary, StatsComp } from '../contract';
import { CatalogIndex } from './catalog';
import { byCarries, compMatches, pickLineup, sortComps } from './comps';
import { set19 } from './mock/set19';

const index = new CatalogIndex(set19);
const comps = pack.comps as StatsComp[];
const kayle = comps.find((c) => c.name === 'Swiftstriker Kayle')!;

test('a comp opens on its most played late board', () => {
  // Kayle's level 8 board is played more than its 9 or 10.
  expect(pickLineup(kayle)?.level).toBe(8);
  const early = { ...kayle, lineups: kayle.lineups.map((l) => ({ ...l, level: l.level - 3 })) };
  expect(pickLineup(early)?.level).toBe(7);
});

test('a board lists its carries, then the dearest, however the pack orders them', () => {
  // Jinx and Kayle cost 4, Swain 3 and Olaf 1; one the set doesn't have goes last.
  const board = ['DA_Kayle19', 'DA_Jinx19', 'DA_Olaf19', 'gone', 'DA_Swain19'];
  const listed = ['DA_Swain19', 'DA_Kayle19', 'DA_Jinx19', 'DA_Olaf19', 'gone'];
  for (const ids of [board, [...board].reverse()])
    expect(byCarries(index, ids, ['DA_Swain19', 'not-on-the-board'])).toEqual(listed);
});

test('the ranked comps sort by each number, best first, and those without it last', () => {
  const up = (ns: number[]) => ns.every((n, i) => !i || ns[i - 1] <= n);
  expect(up(sortComps(comps, 'avg_place').map((c) => c.avg_place))).toBe(true);
  for (const by of ['top4_rate', 'win_rate', 'count'] as const)
    expect(up(sortComps(comps, by).map((c) => -c[by]))).toBe(true);
  const unknown = { ...comps[0], win_rate: null };
  expect(sortComps([unknown, ...comps.slice(1)], 'win_rate').at(-1)).toBe(unknown);
  // The best average of all, on too few boards to go by.
  const lucky = { ...comps[0], avg_place: 1, thin: true };
  expect(sortComps([lucky, ...comps.slice(1)], 'avg_place').at(-1)).toBe(lucky);
});

test('the search finds a comp by its name, a champion or a trait', () => {
  expect(compMatches(kayle, 'swiftstriker', index)).toBe(true);
  expect(compMatches(kayle, 'kayle yorick', index)).toBe(true);
  expect(compMatches(kayle, 'pentakill', index)).toBe(true);
  expect(compMatches(kayle, 'kayle jinx', index)).toBe(false);
});

test('the same search matches saved names, champions and their traits, including partial plans', () => {
  const plan: PlanSummary = {
    id: 'a',
    name: 'My reroll',
    source: 'mine',
    saved: true,
    unit_ids: ['DA_Kayle19', 'unknown'],
    bonus_traits: [],
    empty: false,
  };
  expect(compMatches(plan, 'REROLL kayle pentakill', index)).toBe(true);
  expect(compMatches(plan, 'reroll jinx', index)).toBe(false);
  expect(compMatches({ ...plan, unit_ids: [] }, 'my', index)).toBe(true);
});

test('comps are found by nicknames and without punctuation, as champions are', () => {
  const idOf = (name: string) => index.units.find((u) => u.name === name)!.id;
  const plan = (name: string, ...units: string[]): PlanSummary => ({
    id: name,
    name,
    source: 'mine',
    saved: true,
    unit_ids: units.map(idOf),
    bonus_traits: [],
    empty: false,
  });
  expect(compMatches(plan('a', "Kai'Sa"), 'kaisa', index)).toBe(true);
  expect(compMatches(plan('a', "Kai'Sa"), "kai'sa", index)).toBe(true);
  expect(compMatches(plan('a', 'Twisted Fate'), 'tf', index)).toBe(true);
  expect(compMatches(plan('a', 'Twisted Fate'), 'twistedfate', index)).toBe(true);
  // Not where one word ends and the next begins.
  expect(compMatches(plan('Trickshot Flex', 'Kayle'), 'tf', index)).toBe(false);
});
