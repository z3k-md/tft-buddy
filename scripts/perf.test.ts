import { expect, test } from 'bun:test';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

import { slotStart } from './perf/calls';
import { parse, type Line } from './perf/log';
import { reads, render } from './perf/print';
import { report } from './perf/report';
import { Tally, tallyMatches, type Only } from './perf/tally';

const summarize = (lines: Line[], only?: Only) =>
  report(Tally.of([...tallyMatches(lines, only).values()]));

const sum = (t: number, span: string, more = {}) =>
  ({
    k: 'sum',
    t,
    span,
    n: 10,
    wall_ms: 200,
    self_ms: 100,
    cpu_ms: 100,
    self_cpu_ms: 50,
    max_ms: 9,
    // Ten of 1 to 1.125 ms.
    h: [63, 10],
    ...more,
  }) as Line;
const timed = { cpu_ms: undefined, self_cpu_ms: undefined };
const cpu = (t: number, core_pct: number) =>
  ({
    k: 'cpu',
    t,
    s: 2,
    core_pct,
    processes: { app: core_pct },
    threads: { main: 1 },
    memory_mb: { app: 80 },
  }) as Line;

const log: Line[] = [
  { k: 'session', commit: 'abc', frame: [3440, 1440], shop_fps: 60, span_ns: 1000 },
  cpu(4, 30),
  { k: 'window', t: 10, s: 10, round: '2-1', scene: 'home', panel: false },
  sum(10, 'lane.read', { tag: 'board', in: 'lane:board' }),
  sum(10, 'lane.wait', timed),
  { k: 'count', t: 10, name: 'lane.unchanged', tag: 'gold', n: 5 },
  cpu(14, 10),
  {
    k: 'slow',
    t: 12,
    span: 'ocr',
    wall_ms: 40,
    cpu_ms: 3,
    px: [40, 20],
    thread: 'buddy-lane-gold',
  },
  { k: 'window', t: 20, s: 10, round: '2-1', scene: 'fight', panel: false },
  // Ninety of 16.4 to 18.4 ms.
  sum(20, 'lane.read', { tag: 'board', in: 'lane:board', n: 90, max_ms: 20, h: [96, 90] }),
];

test('slots start where the app says they do', () => {
  expect([0, 7, 8, 16, 63, 64].map(slotStart)).toEqual([0, 0.007, 0.008, 0.016, 0.96, 1.024]);
});

test('steps add up over the windows, and percentiles are of every call', () => {
  const r = summarize(log);
  expect(r.s).toBe(20);
  expect(r.core).toBe(20);
  const [read, wait] = r.steps;
  expect(read).toMatchObject({ name: 'lane.read:board', in: 'lane:board', n: 100, perS: 5 });
  expect(read).toMatchObject({ own: 0.5, all: 1, each: 2, max: 20 });
  // A window's own average would have been under 16.
  expect(read.p50).toBeCloseTo(17.4, 0);
  expect(wait).toMatchObject({ name: 'lane.wait', own: null, busy: 1 });
  expect(r.counts).toEqual([{ name: 'lane.unchanged:gold', n: 5, perS: 0.25 }]);
  expect(r.scenes.map((s) => [s.scene, s.core])).toEqual([
    ['home', 30],
    ['fight', 10],
  ]);
  // 100 spans of a microsecond in 20 s.
  expect(r.main.logger_pct).toBeCloseTo(0.0005, 6);
});

test('a scene counts only its own windows', () => {
  const r = summarize(log, { scene: 'fight' });
  expect(r).toMatchObject({ s: 10, core: 10 });
  expect(r.steps).toHaveLength(1);
  expect(r.steps[0].n).toBe(90);
  expect(r.slow).toHaveLength(1);
  expect(summarize(log, { scene: 'home' }).slow).toHaveLength(0);
});

test('a sample is shared out over the windows it is of', () => {
  const r = summarize([
    ...log.slice(0, 3),
    // From 8 to 13: two seconds in the first window and three in the next.
    { ...cpu(13, 20), s: 5 } as Line,
    { k: 'window', t: 20, s: 10, scene: 'fight', panel: true },
  ]);
  expect(r.scenes).toEqual([
    { scene: 'home', panel: false, s: 10, core: 25 },
    { scene: 'fight', panel: true, s: 10, core: 20 },
  ]);
  expect(r.main).toMatchObject({ core_home_pct: 25, core_fight_pct: null, core_panel_pct: 20 });
});

test('the panel open is told from it closed, and its page reports a window late', () => {
  const lines: Line[] = [
    ...log.slice(0, 3),
    { k: 'window', t: 20, s: 10, scene: 'home', panel: true },
    { k: 'window', t: 30, s: 10, scene: 'home', panel: false },
    sum(30, 'ui.render', { tag: 'panel CompsTab patch', ...timed }),
    sum(30, 'shop'),
  ];
  const names = (panel: string) => summarize(lines, { panel }).steps.map((s) => s.name);
  expect(names('open')).toEqual(['ui.render:panel CompsTab patch']);
  expect(names('closed')).toEqual(['shop']);
});

test("the machine's load is told from the app's own, and the GPU's from everyone's", () => {
  const busy = {
    machine_pct: 30,
    gpu: { machine: { '3d': 90, copy: 5 }, app: { '3d': 1, copy: 4 }, webview: { '3d': 0.5 } },
  };
  const r = summarize([
    { k: 'session', cores: 10 },
    { ...cpu(4, 50), ...busy } as Line,
    // One from before they were sampled counts for neither.
    cpu(8, 50),
    log[2],
  ]);
  expect(r.main).toMatchObject({ others_pct: 25, gpu_pct: 1.5, gpu_all_pct: 90 });
  expect(r.gpu.map((g) => g.engine)).toEqual(['copy', '3d']);
  expect(render(r, 5)).toMatch(/copy +4\.00 +0\.00 +5\.00/);
  expect(summarize(log).main).toMatchObject({ others_pct: null, gpu_pct: null });
});

test('the main numbers come of the steps they are of', () => {
  const r = summarize([
    ...log.slice(0, 3),
    // One in ten past a frame's 16.7 ms.
    sum(10, 'shop', { h: [63, 9, 104, 1] }),
    sum(10, 'shop.read', { in: 'shop', cpu_ms: 5 }),
    sum(10, 'shop.names', { in: 'shop.read', n: 4, cpu_ms: 8 }),
    sum(10, 'shop.check', { in: 'shop.read', n: 1, cpu_ms: 2 }),
    sum(10, 'sight.look', { in: 'board.sight', n: 30, cpu_ms: 15 }),
    { k: 'count', t: 10, name: 'sight.same', n: 90 },
    { k: 'count', t: 10, name: 'capture.callback', tag: 'shop', n: 1000 },
    sum(10, 'marks.capture_to_sent', { tag: 'shown', ...timed }),
    sum(10, 'marks.capture_to_sent', { tag: 'cleared', ...timed, h: [200, 10] }),
    sum(10, 'state.read', { tag: 'board', ...timed }),
    sum(10, 'state.age', { tag: 'board', ...timed, max_ms: 20, h: [96, 50] }),
    { k: 'count', t: 10, name: 'lane.unchanged', tag: 'board', n: 20 },
  ]);
  expect(r.main).toMatchObject({
    game_fps: 100,
    shop_fps: 1,
    shop_on_time_pct: 90,
    shop_read_cpu_ms: 0.5,
    shop_names_cpu_ms: 2,
    unit_look_cpu_ms: 0.5,
    unit_looks_per_s: 3,
    unit_looks_reused_pct: 75,
    outline_painted_p50_ms: null,
  });
  expect(r.main.outline_sent_p95_ms).toBeCloseTo(1, 1);
  expect(r.regions).toHaveLength(1);
  expect(r.regions[0]).toMatchObject({ name: 'board', read: 1, same: 2, toFeatures: [null, null] });
  expect(r.regions[0].age[0]).toBeCloseTo(17.4, 0);
});

test('the time the capture rests between matches is left out of its pace', () => {
  const lines = (rested: number) => [
    ...log.slice(0, 3),
    sum(10, 'shop', { n: 240 }),
    sum(10, 'capture.rest', { n: 6, wall_ms: rested }),
  ];
  expect(summarize(lines(6000)).main.shop_fps).toBe(60);
  expect(summarize(lines(10000)).main.shop_fps).toBeNull();
});

test("a change's way to the features is split up, and what it was in vain counted", () => {
  const count = (name: string, tag: string, n: number) =>
    ({ k: 'count', t: 10, name, tag, n }) as Line;
  const board = { tag: 'board', ...timed };
  const r = summarize([
    ...log.slice(0, 3),
    // One gap of 98 to 107 ms and one of 213 to 229: most changes fall in the longer.
    sum(10, 'capture.look_gap', { ...timed, n: 2, h: [116, 1, 125, 1] }),
    sum(10, 'lane.given', { ...board, wall_ms: 180 }),
    sum(10, 'lane.wait', { ...board, wall_ms: 10 }),
    sum(10, 'lane.read', { tag: 'board', in: 'lane:board', wall_ms: 300 }),
    sum(10, 'state.read', board),
    sum(10, 'state.waited', { ...board, wall_ms: 1000 }),
    sum(10, 'state.seconded', { ...board, n: 3, wall_ms: 360 }),
    sum(10, 'capture.gap', { tag: 'alone', ...timed, n: 90, max_ms: 20, h: [96, 90] }),
    sum(10, 'capture.gap', { tag: 'after a look', ...timed, max_ms: 40, h: [104, 10] }),
    sum(10, 'unit.to_name', { tag: 'looks', ...timed, n: 4 }),
    count('state.doubted', 'board', 5),
    count('lane.moved', 'board', 8),
    count('lane.moved_for_nothing', 'board', 2),
    count('unit.looks_to_name', '1', 3),
    count('unit.looks_to_name', '4 to 9', 1),
  ]);
  const [part] = r.regions;
  expect(part).toMatchObject({ forNothing: 25, doubted: 5, seconded: 3, secondedMs: 120 });
  expect(part.split).toMatchObject({ cut: 18, lane: 1, read: 30, tick: 100 });
  expect(part.split.look).toBeCloseTo((102.4 ** 2 + 221.2 ** 2) / (2 * 323.6), 0);
  expect(r.main.units_named_at_once_pct).toBe(75);
  expect(r.main.shop_gap_after_look_p95_ms).toBeGreaterThan(30);
  expect(render(r, 40)).toMatch(/board +92 +18 +1 +30 +100 +241 +5 +3 +120/);
  expect(reads('scene', [{ name: 'home', report: r }])).toContain('1.0/1.0');
});

test('a log is told apart by its matches, from when each began', () => {
  const two: Line[] = [
    ...log,
    { k: 'window', t: 30, s: 10, scene: 'home', panel: false },
    // Told 12 s after the old match was last seen.
    { k: 'epoch', t: 32, new_match: true, late_s: 12 },
    { k: 'changed', t: 33, shop_fps: 30, frame: [3440, 1440] },
    { k: 'window', t: 40, s: 10, scene: 'home', panel: false },
  ];
  expect([...tallyMatches(two)].map(([match, m]) => [match, m.s])).toEqual([
    [1, 20],
    [2, 20],
  ]);
  const shown = render(summarize(two), 40);
  expect(shown).toContain('shop_fps 60 (changed since)');
  expect(shown).toContain('frame 3440x1440 ');
});

test('a log cut short still reads, and renders against another', () => {
  const text = log.map((l) => JSON.stringify(l)).join('\n') + '\n{"k":"sum","t":3';
  const r = summarize(parse(text));
  const shown = render(r, 40, summarize(log, { scene: 'home' }));
  expect(shown).toContain('frame 3440x1440');
  expect(shown).toMatch(/lane\.read:board +lane:board +5\.0 +0\.50 +0\.50 +1\.00 +2\.000/);
  expect(shown).toMatch(/ocr +12\.0 +40\.0 +3\.0 +40x20 +buddy-lane-gold/);
});

test('a log from before histograms has costs and no percentiles', () => {
  const r = summarize(log.map((l) => (l.k === 'sum' ? { ...l, h: undefined } : l)));
  expect(r.steps[0]).toMatchObject({ own: 0.5, p50: null, max: 20 });
});

const perf = (...args: string[]) =>
  Bun.spawnSync(['bun', join(import.meta.dir, 'perf.ts'), ...args]);

test.each([
  [['--by', 'match', '--against', 'abc'], '--against'],
  [['--by', 'match', '--scene'], '--scene'],
  [['--panel', 'shut'], '--panel takes closed, open'],
  [['--top', 'abc'], '--top takes a number'],
])('%p is refused, not half done', (args, why) => {
  const { exitCode, stderr } = perf(...args);
  expect(exitCode).toBe(1);
  expect(stderr.toString()).toContain(why);
});

test('by match, each has its own numbers, and a lobby is none', () => {
  const dir = mkdtempSync(join(tmpdir(), 'perf-'));
  const path = join(dir, 'evening.jsonl');
  const lines: Line[] = [
    { k: 'window', t: 10, s: 10, scene: 'off', panel: false },
    { k: 'epoch', t: 10, new_match: true },
    { k: 'window', t: 30, s: 20, scene: 'home', panel: false },
    { k: 'epoch', t: 30, new_match: true },
    { k: 'window', t: 60, s: 30, scene: 'fight', panel: false },
  ];
  try {
    writeFileSync(path, lines.map((l) => JSON.stringify(l)).join('\n'));
    const matches = (...only: string[]) =>
      JSON.parse(perf(path, '--by', 'match', '--json', ...only).stdout.toString()).map(
        (g: { match: string; s: number }) => [g.match, g.s]
      );
    expect(matches()).toEqual([
      ['evening #2', 20],
      ['evening #3', 30],
    ]);
    expect(matches('--scene', 'fight')).toEqual([['evening #3', 30]]);
  } finally {
    rmSync(dir, { recursive: true });
  }
});
