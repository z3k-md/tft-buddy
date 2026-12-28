// Sums up a performance log (src-tauri/src/perf.rs; what its lines hold: crates/perf/src/lib.rs):
// where the CPU time went, by thread, by timed step and by what was on screen.
//
//   bun scripts/perf.ts [log] [--scene fight] [--against older-log] [--top 40]
//
// `log` is a path, default the newest in `perf` in data-dir.ts's folder. `--scene` counts only
// the windows with that scene ("off" for the lobby); `--against` puts another log's cost beside each
// step's.
//
// CPU is in percent of one core: 100 is a core kept busy. A step's own cost leaves out the steps
// inside it, so the own costs add up without counting anything twice. Percentiles are the calls'
// average of each window's.

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

import { DATA_DIR } from './data-dir';
import { parseJsonl } from './jsonl';

interface Window {
  k: 'window';
  t: number;
  s: number;
  round?: string;
  scene?: string;
  panel: boolean;
}
interface Sum {
  k: 'sum';
  t: number;
  span: string;
  tag?: string;
  in?: string;
  n: number;
  wall_ms: number;
  self_ms: number;
  cpu_ms?: number;
  self_cpu_ms?: number;
  p50_ms: number;
  p95_ms: number;
  max_ms: number;
}
interface Slow {
  k: 'slow';
  t: number;
  span: string;
  tag?: string;
  in?: string;
  wall_ms: number;
  cpu_ms?: number;
  px?: [number, number];
  thread: string;
}
interface Count {
  k: 'count';
  t: number;
  name: string;
  tag?: string;
  n: number;
}
interface Cpu {
  k: 'cpu';
  t: number;
  s: number;
  core_pct: number;
  processes: Record<string, number>;
  threads: Record<string, number>;
  memory_mb: Record<string, number>;
}
type Session = { k: 'session' } & Record<string, unknown>;
export type Line = Session | Window | Sum | Slow | Count | Cpu;

export interface Step {
  /** "lane.read:board", and the step it ran in. */
  name: string;
  in: string;
  n: number;
  perS: number;
  /** Percent of one core, without the steps inside it and with them; null when only timed. */
  own: number | null;
  all: number | null;
  /** Share of the time it was running, on average: over 100 runs on several threads at once. */
  busy: number;
  p50: number;
  p95: number;
  max: number;
}

export interface Report {
  session: Session | undefined;
  /** Seconds covered. */
  s: number;
  core: number;
  processes: [string, number][];
  threads: [string, number][];
  memory: [string, number][];
  scenes: { scene: string; s: number; core: number }[];
  steps: Step[];
  counts: { name: string; n: number; perS: number }[];
  slow: Slow[];
}

export const parse = parseJsonl<Line>;

const named = (name: string, tag?: string) => (tag ? `${name}:${tag}` : name);

/** Averages of samples' values by name, each sample weighed by its length; the largest first. */
function averages(samples: Cpu[], of: (c: Cpu) => Record<string, number>): [string, number][] {
  const s = samples.reduce((a, c) => a + c.s, 0);
  const sums = new Map<string, number>();
  for (const c of samples)
    for (const [name, v] of Object.entries(of(c))) sums.set(name, (sums.get(name) ?? 0) + v * c.s);
  return [...sums].map(([name, v]): [string, number] => [name, v / s]).sort((a, b) => b[1] - a[1]);
}

export function summarize(lines: Line[], scene?: string): Report {
  const of = <K extends Line['k']>(k: K) =>
    lines.filter((l): l is Extract<Line, { k: K }> => l.k === k);
  const sceneOf = (w: Window) => w.scene ?? 'unknown';
  const all = of('window');
  const windows = all.filter((w) => !scene || sceneOf(w) === scene);
  const s = windows.reduce((a, w) => a + w.s, 0);
  // A window's sums and counts carry its end; samples and slow calls fall somewhere in it.
  const ends = new Set(windows.map((w) => w.t));
  const around = (t: number) => all.find((w) => t <= w.t && t > w.t - w.s);
  const inside = (t: number) => {
    const w = around(t);
    return w ? ends.has(w.t) : !scene;
  };

  const steps = new Map<string, Step & { cpu: number; self: number; timed: boolean }>();
  for (const l of of('sum').filter((l) => ends.has(l.t))) {
    const [name, parent] = [named(l.span, l.tag), l.in ?? ''];
    const key = `${parent}>${name}`;
    let step = steps.get(key);
    if (!step) {
      const zero = { n: 0, perS: 0, own: null, all: null, busy: 0, p50: 0, p95: 0, max: 0 };
      steps.set(key, (step = { name, in: parent, ...zero, cpu: 0, self: 0, timed: false }));
    }
    step.n += l.n;
    step.busy += l.wall_ms;
    step.p50 += l.p50_ms * l.n;
    step.p95 += l.p95_ms * l.n;
    step.max = Math.max(step.max, l.max_ms);
    step.timed ||= l.cpu_ms !== undefined;
    step.cpu += l.cpu_ms ?? 0;
    step.self += l.self_cpu_ms ?? 0;
  }
  // Milliseconds of `s` seconds, as a percent.
  const percent = (ms: number) => ms / (s * 10);
  const counts = new Map<string, number>();
  for (const l of of('count').filter((l) => ends.has(l.t)))
    counts.set(named(l.name, l.tag), (counts.get(named(l.name, l.tag)) ?? 0) + l.n);

  const samples = of('cpu').filter((c) => inside(c.t));
  const mean = (cs: Cpu[]) =>
    cs.reduce((a, c) => a + c.core_pct * c.s, 0) / (cs.reduce((a, c) => a + c.s, 0) || 1);
  return {
    session: of('session')[0],
    s,
    core: mean(samples),
    processes: averages(samples, (c) => c.processes),
    threads: averages(samples, (c) => c.threads),
    memory: averages(samples, (c) => c.memory_mb),
    scenes: [...new Set(windows.map(sceneOf))]
      .map((name) => ({
        scene: name,
        s: windows.filter((w) => sceneOf(w) === name).reduce((a, w) => a + w.s, 0),
        core: mean(
          samples.filter((c) => {
            const w = around(c.t);
            return w && sceneOf(w) === name;
          })
        ),
      }))
      .sort((a, b) => b.s - a.s),
    steps: [...steps.values()]
      .map(({ cpu, self, timed, ...step }) => ({
        ...step,
        perS: step.n / s,
        own: timed ? percent(self) : null,
        all: timed ? percent(cpu) : null,
        busy: percent(step.busy),
        p50: step.p50 / step.n,
        p95: step.p95 / step.n,
      }))
      .sort((a, b) => (b.own ?? -1) - (a.own ?? -1) || b.busy - a.busy),
    counts: [...counts]
      .map(([name, n]) => ({ name, n, perS: n / s }))
      .sort((a, b) => a.name.localeCompare(b.name)),
    slow: of('slow')
      .filter((l) => inside(l.t))
      .sort((a, b) => b.wall_ms - a.wall_ms),
  };
}

/** Columns lined up, the first on the left and the rest on the right. */
export function table(head: string[], rows: string[][]): string {
  const widths = head.map((h, i) => Math.max(h.length, ...rows.map((r) => r[i].length)));
  return [head, ...rows]
    .map((r) => r.map((c, i) => (i ? c.padStart(widths[i]) : c.padEnd(widths[i]))).join('  '))
    .map((l) => `  ${l.trimEnd()}`)
    .join('\n');
}

export function render(r: Report, top: number, against?: Report): string {
  const f = (v: number | null, digits = 2) => (v === null ? '-' : v.toFixed(digits));
  const out: string[] = [];
  const section = (title: string, head: string[], rows: string[][]) => {
    if (rows.length) out.push(`\n${title}\n${table(head, rows)}`);
  };
  const { k: _, ...about } = r.session ?? { k: 'session' };
  out.push(
    Object.entries(about)
      .map(([k, v]) => `${k} ${Array.isArray(v) ? v.join('x') : v}`)
      .join(' · ')
  );
  out.push(
    `${(r.s / 60).toFixed(1)} min; ${f(r.core, 1)}% of one core on average` +
      (against ? ` (was ${f(against.core, 1)}%)` : '')
  );
  section(
    'By scene',
    ['scene', 'min', 'core %'],
    r.scenes.map((s) => [s.scene, f(s.s / 60, 1), f(s.core, 1)])
  );
  const memory = new Map(r.memory);
  section(
    'Processes',
    ['process', 'core %', 'MB'],
    r.processes.map(([name, v]) => [name, f(v), f(memory.get(name) ?? 0, 0)])
  );
  section(
    "The app's threads",
    ['thread', 'core %'],
    r.threads.filter(([, v]) => v >= 0.01).map(([name, v]) => [name, f(v)])
  );

  const before = new Map(against?.steps.map((s) => [`${s.in}>${s.name}`, s]));
  const cost = r.steps.filter((s) => s.own !== null);
  const explained = cost.reduce((a, s) => a + (s.own ?? 0), 0);
  section(
    `Steps by their own CPU (${f(explained, 1)}% of a core in all; OCR's engine runs on unnamed threads)`,
    ['step', 'in', 'calls/s', 'own %', ...(against ? ['was %'] : []), 'all %'].concat(
      'p50 ms',
      'p95 ms',
      'max ms'
    ),
    cost.slice(0, top).map((s) => {
      const was = before.get(`${s.in}>${s.name}`)?.own ?? null;
      const row = [s.name, s.in, f(s.perS, 1), f(s.own), ...(against ? [f(was)] : []), f(s.all)];
      return row.concat(f(s.p50), f(s.p95), f(s.max, 1));
    })
  );
  section(
    'Waits, and what the windows timed (clock time only)',
    ['step', 'calls/s', 'busy %', 'p50 ms', 'p95 ms', 'max ms'],
    r.steps
      .filter((s) => s.own === null)
      .slice(0, top)
      .map((s) => [s.name, f(s.perS, 1), f(s.busy), f(s.p50), f(s.p95), f(s.max, 1)])
  );
  section(
    'Counts',
    ['what', 'n', 'per s'],
    r.counts.map((c) => [c.name, String(c.n), f(c.perS, 1)])
  );
  section(
    'Slowest calls',
    ['step', 'in', 'at s', 'ms', 'CPU ms', 'pixels', 'thread'],
    r.slow
      .slice(0, 20)
      .map((s) => [
        named(s.span, s.tag),
        s.in ?? '',
        f(s.t, 1),
        f(s.wall_ms, 1),
        f(s.cpu_ms ?? null, 1),
        s.px?.join('x') ?? '',
        s.thread,
      ])
  );
  return out.join('\n');
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  const option = (name: string) => {
    const at = args.indexOf(`--${name}`);
    return at < 0 ? undefined : args.splice(at, 2)[1];
  };
  const [scene, against, top] = [option('scene'), option('against'), option('top')];
  const dir = join(DATA_DIR, 'perf');
  const newest = () => {
    const logs = existsSync(dir) ? readdirSync(dir).filter((f) => f.endsWith('.jsonl')) : [];
    const last = logs.sort().at(-1);
    return last && join(dir, last);
  };
  const file = args[0] ?? newest();
  if (!file || !existsSync(file)) {
    console.error(
      `No log at ${file ?? dir}: turn on Enable performance logging in Settings and play a game.`
    );
    process.exit(1);
  }
  const load = (path: string) => summarize(parse(readFileSync(path, 'utf8')), scene);
  const report = load(file);
  if (!report.s) {
    console.error(`${file} has no ${scene ? `"${scene}" ` : ''}windows.`);
    process.exit(1);
  }
  console.log(file);
  console.log(render(report, Number(top ?? 40), against ? load(against) : undefined));
}
