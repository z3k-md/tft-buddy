// `bun test`. The stats types in statsTypes.ts against what Rust sends (the comps and emblems of a real
// pack, crates/link/tests/fixtures/stats.json, and the builds Rust ranks from it, stats_builds.json,
// kept current by crates/link/tests/stats.rs; the overview, src-tauri/src/stats.rs; and the
// answers from the ranked boards, kept current by crates/link/tests/boards.rs), and the rules stats.ts shares between
// the screens.
import { expect, test } from 'bun:test';
import pack from '../../crates/link/tests/fixtures/stats.json';
import fits from '../../crates/link/tests/fixtures/board_fits.json';
import compViews from '../../crates/link/tests/fixtures/comp_views.json';
import split from '../../crates/link/tests/fixtures/emblem_split.json';
import answers from '../../crates/link/tests/fixtures/explorer.json';
import kept from '../../crates/link/tests/fixtures/stats_builds.json';
import finishes from '../../crates/link/tests/fixtures/stats_finishes.json';
import overviews from '../../src-tauri/tests/fixtures/stats_overviews.json';
import { array } from '../check';
import { mountSetup, pending, settled } from '../testing';
import {
  builds,
  compView,
  emblemSplit,
  explored,
  finish,
  fit,
  statsComp,
  statsEmblem,
  statsOverview,
} from './types.check';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from './catalog';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import {
  ago,
  byCarries,
  compMatches,
  fmtDelta,
  fmtShare,
  grade,
  lobbyLabel,
  pickLineup,
  preferredBuild,
  sortComps,
  statsLine,
  useStats,
} from './stats';
import type { PlannerBridge } from './bridge';
import type { Builds, StatsComp, StatsOverview } from './statsTypes';
import type { PlanSummary } from './types';

test("a real pack's comps and emblems match statsTypes.ts", () => {
  array(statsComp)(pack.comps, 'stats.json comps');
  array(statsEmblem)(pack.emblems, 'stats.json emblems');
  expect(pack.comps.length).toBeGreaterThan(0);
});

test('the finishes Rust ranks match statsTypes.ts', () => {
  for (const group of finishes) array(finish)(group.finishes, 'stats_finishes.json');
});

test('the overviews Rust sends match statsTypes.ts', () => {
  array(statsOverview)(overviews, 'stats_overviews.json');
});

test("the ranked boards' answers match statsTypes.ts", () => {
  array(explored)(answers, 'explorer.json');
  array(fit)(fits, 'board_fits.json');
  array(compView)(compViews, 'comp_views.json');
  array(emblemSplit)(split, 'emblem_split.json');
});

test("Rust's ranked builds match statsTypes.ts", () => {
  const all = array(builds)(kept, 'stats_builds.json');
  for (const b of all) {
    const whole = (ids: string[]) => ids.length === 3 || ids.join() === 'DA_ThiefsGloves';
    expect(b.builds.every((r) => whole(r.item_ids))).toBe(true);
    // Ranked rows come first.
    for (const rows of [b.builds, b.items]) {
      const firstThin = rows.findIndex((r) => r.thin);
      if (firstThin >= 0) expect(rows.slice(firstThin).every((r) => r.thin)).toBe(true);
    }
  }
});

test("the preferred items are the pack's first build, if enough boards had it", () => {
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

test('a share under one percent keeps a decimal', () => {
  expect([0.699, 0.0149, 0.0072].map(fmtShare)).toEqual(['70%', '1%', '0.7%']);
});

test('the lobby and the age read as a player says them', () => {
  expect(lobbyLabel('na1', 2000, null)).toBe('NA · Emerald+');
  expect(lobbyLabel('euw1', 2800, null)).toBe('EUW · Master+');
  expect(lobbyLabel('NA, KR', 2000, 'challenger')).toBe('NA, KR · Challenger');
  expect(lobbyLabel('KR', 2000, 'master', 'lobby')).toBe('KR · Master+ lobbies');
  expect(ago(0, 30_000)).toBe('just now');
  expect(ago(0, 12 * 60_000)).toBe('12 min ago');
  expect(ago(0, 3 * 3600_000)).toBe('3 h ago');
  expect(ago(0, 72 * 3600_000)).toBe('3 d ago');
  const line = statsLine(
    {
      ...pack,
      comps,
      emblems: [],
      items: [],
      explorer_boards: null,
      rank: null,
      rank_by: 'player',
      average: null,
    },
    null,
    0
  );
  expect(line).toBe('Patch 19.2 · NA · Emerald+ · 215,224 boards');
});

test('a comp opens on its most played late board', () => {
  // Kayle's level 8 board is played more than its 9 or 10.
  expect(pickLineup(kayle)?.level).toBe(8);
  const early = { ...kayle, lineups: kayle.lineups.map((l) => ({ ...l, level: l.level - 3 })) };
  expect(pickLineup(early)?.level).toBe(7);
});

test('a board lists its carries, then the dearest, however the pack orders them', () => {
  const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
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

test("a comp's numbers are graded around an average player's", () => {
  const avg = [4.2, 4.4, 4.5, 4.6, 5].map((n) => grade('avg_place', n));
  expect(avg).toEqual(['best', 'better', 'par', 'worse', 'worst']);
  expect([0.56, 0.5, 0.44].map((n) => grade('top4_rate', n))).toEqual(['best', 'par', 'worst']);
  expect([0.17, 0.125, 0.09].map((n) => grade('win_rate', n))).toEqual(['best', 'par', 'worst']);
  // Among Challengers, who average 4.2, a 4.4 is a bad comp.
  const challengers = { avg_place: 4.2, top4_rate: 0.56, win_rate: 0.16 };
  expect([4, 4.2, 4.4].map((n) => grade('avg_place', n, challengers))).toEqual([
    'best',
    'par',
    'worst',
  ]);
  expect(grade('delta', 0, challengers)).toBe('par');
});

test('the search finds a comp by its name, a champion or a trait', () => {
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
  const { overview, pack } = mountSetup(() => useStats(bridge)).result;
  await settled();
  changed();
  expect(asked).toHaveLength(2);
  const ready = (overviews as StatsOverview[]).find((o) => o.pack)!;
  asked[1].resolve(ready);
  await settled();
  asked[0].resolve({ status: { kind: 'loading' }, fetched_ms: null, pack: null });
  await settled();
  expect(overview.value).toBe(ready);
  expect(pack.value).toBe(ready.pack);
  // One that fails leaves what was there.
  changed();
  asked[2].reject('no backend');
  await settled();
  expect(overview.value).toBe(ready);
});
