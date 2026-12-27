// `bun test`. The stats types in types.ts against what Rust sends (the comps and emblems of a real
// pack, crates/link/tests/fixtures/stats.json, and the builds Rust ranks from it, stats_builds.json,
// kept current by crates/link/tests/stats.rs; the overview, src-tauri/src/stats.rs; and Explorer's
// answers, kept current by crates/link/tests/boards.rs), and the rules stats.ts shares between
// the screens.
import { expect, test } from 'bun:test';
import pack from '../../crates/link/tests/fixtures/stats.json';
import compViews from '../../crates/link/tests/fixtures/comp_views.json';
import split from '../../crates/link/tests/fixtures/emblem_split.json';
import explored from '../../crates/link/tests/fixtures/explorer.json';
import kept from '../../crates/link/tests/fixtures/stats_builds.json';
import overviews from '../../src-tauri/tests/fixtures/stats_overviews.json';
import { array } from '../check';
import { mountSetup, pending, settled } from '../testing';
import {
  builds,
  compView,
  emblemSplit,
  exploration,
  statsComp,
  statsEmblem,
  statsOverview,
} from './types.check';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from './catalog';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import {
  ago,
  byConfidence,
  compMatches,
  findPlans,
  fmtDelta,
  grade,
  lineupUnits,
  lobbyLabel,
  pickLineup,
  planWith,
  preferredBuild,
  rankRows,
  sortComps,
  statsLine,
  useStats,
} from './stats';
import type { PlannerBridge } from './bridge';
import type { Builds, PlanSummary, StatsComp, StatsOverview } from './types';

test("a real pack's comps and emblems match types.ts", () => {
  array(statsComp)(pack.comps, 'stats.json comps');
  array(statsEmblem)(pack.emblems, 'stats.json emblems');
  expect(pack.comps.length).toBeGreaterThan(0);
});

test('the overviews Rust sends match types.ts', () => {
  array(statsOverview)(overviews, 'stats_overviews.json');
});

test("Explorer's answers match types.ts", () => {
  array(exploration)(explored, 'explorer.json');
  array(compView)(compViews, 'comp_views.json');
  array(emblemSplit)(split, 'emblem_split.json');
});

test("Rust's ranked builds match types.ts", () => {
  const all = array(builds)(kept, 'stats_builds.json');
  for (const b of all) {
    expect(b.builds.every((r) => r.item_ids.length === 3)).toBe(true);
    // Ranked rows come first.
    for (const rows of [b.builds, b.items]) {
      const firstThin = rows.findIndex((r) => r.thin);
      if (firstThin >= 0) expect(rows.slice(firstThin).every((r) => r.thin)).toBe(true);
    }
  }
});

test("the preferred items are the item strip's first build, if enough boards had it", () => {
  const all = (kept as Builds[]).find((b) => !b.holding.length)!;
  expect(preferredBuild(all)).toBe(all.builds[0]);
  const few = { ...all, builds: [{ ...all.builds[0], count: 24, thin: true }] };
  expect(preferredBuild(few)).toBeNull();
  expect(preferredBuild({ ...all, builds: [] })).toBeNull();
  expect(preferredBuild(null)).toBeNull();
});

const comps = pack.comps as StatsComp[];
const kayle = comps.find((c) => c.name === 'Swiftstriker Kayle')!;

test('a delta reads with a real minus sign and never as -0', () => {
  expect([-0.503, 0.165, -0.004, 0].map(fmtDelta)).toEqual(['−0.50', '+0.17', '±0.00', '±0.00']);
});

test('the lobby and the age read as a player says them', () => {
  expect(lobbyLabel('na1', 2000)).toBe('NA · Emerald+');
  expect(lobbyLabel('euw1', 2800)).toBe('EUW · Master+');
  expect(ago(0, 30_000)).toBe('just now');
  expect(ago(0, 12 * 60_000)).toBe('12 min ago');
  expect(ago(0, 3 * 3600_000)).toBe('3 h ago');
  expect(ago(0, 72 * 3600_000)).toBe('3 d ago');
  const line = statsLine(
    { ...pack, comps, emblems: [], items: [], explorer_boards: null },
    null,
    0
  );
  expect(line).toBe('Patch 19.2 · NA · Emerald+ · 215,224 boards');
});

test('a comp opens on its most played late board, and any level can be asked for', () => {
  // Kayle's level 8 board is played more than its 9 or 10.
  expect(pickLineup(kayle)?.level).toBe(8);
  const early = { ...kayle, lineups: kayle.lineups.map((l) => ({ ...l, level: l.level - 3 })) };
  expect(pickLineup(early)?.level).toBe(7);
});

test('a board lists its units by cost then name, however the pack orders them', () => {
  const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
  // Jinx and Kayle cost 4, Swain 3 and Olaf 1; one the set doesn't have goes last.
  const board = ['DA_Kayle19', 'DA_Jinx19', 'DA_Olaf19', 'gone', 'DA_Swain19'];
  const units = lineupUnits(index, board, ['DA_Jinx19', 'DA_Swain19', 'not-on-the-board']);
  expect(units.map((u) => [u.id, u.carry])).toEqual([
    ['DA_Olaf19', false],
    ['DA_Swain19', true],
    ['DA_Jinx19', true],
    ['DA_Kayle19', false],
    ['gone', false],
  ]);
  const reversed = lineupUnits(index, [...board].reverse(), []);
  expect(reversed.map((u) => u.id)).toEqual(units.map((u) => u.id));
});

test('saved plans: the active one first, each board once, never an empty one', () => {
  const plan = (id: string, ...unit_ids: string[]): PlanSummary => ({
    id,
    name: id,
    source: 'mine',
    saved: true,
    updated_ms: 0,
    unit_ids,
    bonus_traits: [],
  });
  const plans = [
    plan('a', 'x', 'y'),
    plan('empty'),
    plan('b', 'y', 'x', 'x'),
    plan('c', 'x'),
    plan('empty 2'),
  ];
  const shown = (active: string) =>
    findPlans(plans, '', new CatalogIndex(catalogFromSetpack(setpack as SetPackJson)), active).map(
      (p) => p.id
    );
  expect(shown('c')).toEqual(['c', 'a']);
  expect(shown('b')).toEqual(['b', 'c']);
  expect(shown('empty')).toEqual(['a', 'c']);

  expect(planWith(plans, ['y', 'x'], [], 'c')?.id).toBe('a');
  expect(planWith(plans, ['y', 'x'], [], 'b')?.id).toBe('b');
  expect(planWith(plans, ['y'], [], 'c')).toBeUndefined();
  // An emblem makes it another board.
  expect(planWith(plans, ['y', 'x'], ['jazz'], 'c')).toBeUndefined();
  expect(planWith(plans, [], [], 'empty')).toBeUndefined();

  // An unsaved board never stands in for the saved one it matches.
  plans.unshift({ ...plan('draft', 'x'), saved: false });
  expect(shown('draft')).toEqual(['draft', 'a', 'c']);
  expect(planWith(plans, ['x'], [], 'a')?.id).toBe('c');
});

test('the Meta list sorts by each number, best first until flipped', () => {
  const order = (...args: [Parameters<typeof sortComps>[1], boolean]) =>
    sortComps(comps, ...args).map((c) => c[args[0]]);
  const up = (ns: number[]) => ns.every((n, i) => !i || ns[i - 1] <= n);
  expect(up(order('avg_place', false))).toBe(true);
  expect(up(order('avg_place', true).reverse())).toBe(true);
  for (const by of ['top4_rate', 'win_rate', 'count'] as const) {
    expect(up(order(by, false).reverse())).toBe(true);
    expect(up(order(by, true))).toBe(true);
  }
});

test("a comp's numbers are graded around an average player's", () => {
  const avg = [4.2, 4.4, 4.5, 4.6, 5].map((n) => grade('avg_place', n));
  expect(avg).toEqual(['best', 'better', 'par', 'worse', 'worst']);
  expect([0.56, 0.5, 0.44].map((n) => grade('top4_rate', n))).toEqual(['best', 'par', 'worst']);
  expect([0.17, 0.125, 0.09].map((n) => grade('win_rate', n))).toEqual(['best', 'par', 'worst']);
});

test('the Meta search finds a comp by its name, a champion or a trait', () => {
  const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
  expect(compMatches(kayle, 'swiftstriker', index)).toBe(true);
  expect(compMatches(kayle, 'kayle yorick', index)).toBe(true);
  expect(compMatches(kayle, 'pentakill', index)).toBe(true);
  expect(compMatches(kayle, 'kayle jinx', index)).toBe(false);
});

test('the same search matches saved names, champions and their traits, including partial plans', () => {
  const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
  const plan: PlanSummary = {
    id: 'a',
    name: 'My reroll',
    source: 'mine',
    saved: true,
    updated_ms: 0,
    unit_ids: ['DA_Kayle19', 'unknown'],
    bonus_traits: [],
  };
  expect(compMatches(plan, 'REROLL kayle pentakill', index)).toBe(true);
  expect(compMatches(plan, 'reroll jinx', index)).toBe(false);
  expect(compMatches({ ...plan, unit_ids: [] }, 'my', index)).toBe(true);
});

test('comps are found by nicknames and without punctuation, as champions are', () => {
  const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
  const idOf = (name: string) => index.units.find((u) => u.name === name)!.id;
  const plan = (name: string, ...units: string[]): PlanSummary => ({
    id: name,
    name,
    source: 'mine',
    saved: true,
    updated_ms: 0,
    unit_ids: units.map(idOf),
    bonus_traits: [],
  });
  expect(compMatches(plan('a', "Kai'Sa"), 'kaisa', index)).toBe(true);
  expect(compMatches(plan('a', "Kai'Sa"), "kai'sa", index)).toBe(true);
  expect(compMatches(plan('a', 'Twisted Fate'), 'tf', index)).toBe(true);
  expect(compMatches(plan('a', 'Twisted Fate'), 'twistedfate', index)).toBe(true);
  // Not where one word ends and the next begins.
  expect(compMatches(plan('Trickshot Flex', 'Kayle'), 'tf', index)).toBe(false);
});

test('rows rank on delta plus noise: a solid row tops a thin one with a bigger delta', () => {
  const rows = byConfidence([
    { key: 'thin', count: 40, delta: -0.6 },
    { key: 'solid', count: 3000, delta: -0.3 },
  ]);
  expect(rows.map((r) => r.key)).toEqual(['solid', 'thin']);
});

test('emblem rows rank as builds do: tiny rows dropped, thin ones after the solid ones', () => {
  const rows = rankRows([
    { key: 'tiny', count: 3, delta: -2 },
    { key: 'thin', count: 25, delta: -1 },
    { key: 'solid', count: 1000, delta: -0.4 },
    { key: 'worse', count: 800, delta: 0.1 },
  ]);
  expect(rows.map((r) => r.key)).toEqual(['solid', 'worse', 'thin']);
});

test('the overview is asked for again on each event, and an older answer never replaces a newer one', async () => {
  const asked: ReturnType<typeof pending<StatsOverview>>[] = [];
  let changed = () => {};
  const bridge = {
    stats: () => {
      asked.push(pending());
      return asked.at(-1)!.promise;
    },
    onStats: async (cb: () => void) => {
      changed = cb;
      return () => undefined;
    },
  } as unknown as PlannerBridge;
  const { overview, comps } = mountSetup(() => useStats(bridge)).result;
  await settled();
  changed();
  expect(asked).toHaveLength(2);
  const ready = (overviews as StatsOverview[]).find((o) => o.pack)!;
  asked[1].resolve(ready);
  await settled();
  asked[0].resolve({ status: { kind: 'loading' }, fetched_ms: null, pack: null });
  await settled();
  expect(overview.value).toBe(ready);
  expect([...comps.value.keys()]).toEqual(ready.pack!.comps.map((c) => c.key));
  // One that fails leaves what was there.
  changed();
  asked[2].reject('no backend');
  await settled();
  expect(overview.value).toBe(ready);
});
