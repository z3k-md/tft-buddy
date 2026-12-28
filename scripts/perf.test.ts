import { expect, test } from 'bun:test';
import { parse, render, summarize, type Line } from './perf';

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
    p50_ms: 1,
    p95_ms: 2,
    max_ms: 9,
    ...more,
  }) as Line;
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
  { k: 'session', commit: 'abc', frame: [3440, 1440] },
  cpu(4, 30),
  { k: 'window', t: 10, s: 10, round: '2-1', scene: 'home', panel: false },
  sum(10, 'lane.read', { tag: 'board', in: 'lane:board' }),
  sum(10, 'lane.wait', { cpu_ms: undefined, self_cpu_ms: undefined }),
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
  sum(20, 'lane.read', { tag: 'board', in: 'lane:board', n: 30, p50_ms: 5, max_ms: 20 }),
];

test('steps add up over the windows', () => {
  const r = summarize(log);
  expect(r.s).toBe(20);
  expect(r.core).toBe(20);
  const [read, wait] = r.steps;
  expect(read).toMatchObject({ name: 'lane.read:board', in: 'lane:board', n: 40, perS: 2 });
  expect(read).toMatchObject({ own: 0.5, all: 1, p50: 4, max: 20 });
  expect(wait).toMatchObject({ name: 'lane.wait', own: null, busy: 1 });
  expect(r.counts).toEqual([{ name: 'lane.unchanged:gold', n: 5, perS: 0.25 }]);
  expect(r.scenes.map((s) => [s.scene, s.core])).toEqual([
    ['home', 30],
    ['fight', 10],
  ]);
});

test('a scene counts only its own windows', () => {
  const r = summarize(log, 'fight');
  expect(r).toMatchObject({ s: 10, core: 10 });
  expect(r.steps).toHaveLength(1);
  expect(r.steps[0].n).toBe(30);
  expect(r.slow).toHaveLength(1);
  expect(summarize(log, 'home').slow).toHaveLength(0);
});

test('a log cut short still reads, and renders against another', () => {
  const text = log.map((l) => JSON.stringify(l)).join('\n') + '\n{"k":"sum","t":3';
  const r = summarize(parse(text));
  const shown = render(r, 40, summarize(log, 'home'));
  expect(shown).toContain('frame 3440x1440');
  expect(shown).toMatch(/lane\.read:board +lane:board +2\.0 +0\.50 +0\.50/);
  expect(shown).toMatch(/ocr +12\.0 +40\.0 +3\.0 +40x20 +buddy-lane-gold/);
});
