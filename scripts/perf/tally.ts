import { Calls } from './calls';
import {
  named,
  panelOf,
  sceneOf,
  type Count,
  type Cpu,
  type Line,
  type Session,
  type Slow,
  type Sum,
  type Window,
} from './log';

/** Kept of the slowest calls. */
const SLOWEST = 20;

/** Percentages by name, each times the seconds it held. */
type Shares = Map<string, number>;
const add = (to: Shares, from: Iterable<[string, number]>, seconds = 1) => {
  for (const [name, v] of from) to.set(name, (to.get(name) ?? 0) + v * seconds);
};
/** Of the GPU: everything, and the app's two kinds of process. */
const WHOSE = ['machine', 'app', 'webview'] as const;

/** What `map` has for `key`, made when it has nothing. */
function entry<K, V>(map: Map<K, V>, key: K, make: () => V): V {
  let value = map.get(key);
  if (value === undefined) map.set(key, (value = make()));
  return value;
}

/** A scene with the panel open, or closed. */
interface Scene {
  scene: string;
  panel: boolean;
  s: number;
  /** The seconds the CPU was sampled for, and percent of a core times those. */
  sampled: number;
  core: number;
}

/** What one span did inside one other: "lane.read:board" in "lane:board". */
interface Step {
  name: string;
  in: string;
  calls: Calls;
}

/** What some windows of some logs held, added up. */
export class Tally {
  sessions: Session[] = [];
  /** Of the logs' settings, those changed while they were open. */
  changed = new Set<string>();
  s = 0;
  scenes = new Map<string, Scene>();
  steps = new Map<string, Step>();
  counts: Shares = new Map();
  slow: Slow[] = [];
  /** What timing the spans took, ms. */
  timing = 0;

  /** The seconds each kind of sample was taken for; the rest is times those. */
  sampled = 0;
  processes: Shares = new Map();
  threads: Shares = new Map();
  memory: Shares = new Map();
  machineSampled = 0;
  /** Percent of all the machine's cores, less the app's. */
  others = 0;
  gpuSampled = 0;
  /** By the kind of engine. */
  gpu = new Map<string, Record<(typeof WHOSE)[number], number>>();

  /** One tally of several. */
  static of(tallies: Tally[]): Tally {
    const all = new Tally();
    for (const t of tallies) all.add(t);
    return all;
  }

  private add(t: Tally) {
    this.sessions.push(...t.sessions);
    t.changed.forEach((name) => this.changed.add(name));
    this.s += t.s;
    this.timing += t.timing;
    this.sampled += t.sampled;
    this.machineSampled += t.machineSampled;
    this.others += t.others;
    this.gpuSampled += t.gpuSampled;
    for (const { scene, panel, s, sampled, core } of t.scenes.values()) {
      const to = this.sceneOf(scene, panel);
      to.s += s;
      to.sampled += sampled;
      to.core += core;
    }
    for (const step of t.steps.values()) this.stepOf(step.in, step.name).calls.add(step.calls);
    for (const by of ['counts', 'processes', 'threads', 'memory'] as const) add(this[by], t[by]);
    for (const [kind, engine] of t.gpu)
      for (const whose of WHOSE) this.engineOf(kind)[whose] += engine[whose];
    this.addSlow(...t.slow);
  }

  addWindow(w: Window) {
    this.s += w.s;
    this.sceneOf(sceneOf(w), w.panel).s += w.s;
  }

  addSum(l: Sum, spanMs: number) {
    if (l.cpu_ms !== undefined) this.timing += l.n * spanMs;
    this.stepOf(l.in ?? '', named(l.span, l.tag)).calls.add(Calls.of(l));
  }

  addCount(l: Count) {
    add(this.counts, [[named(l.name, l.tag), l.n]]);
  }

  /** Adds the `s` seconds of a sample that fall in window `w`. */
  addSample(l: Cpu, s: number, w: Window, cores: number) {
    this.sampled += s;
    const scene = this.sceneOf(sceneOf(w), w.panel);
    scene.sampled += s;
    scene.core += l.core_pct * s;
    add(this.processes, Object.entries(l.processes), s);
    add(this.threads, Object.entries(l.threads), s);
    add(this.memory, Object.entries(l.memory_mb), s);
    if (l.machine_pct != null && cores) {
      this.machineSampled += s;
      this.others += Math.max(0, l.machine_pct - l.core_pct / cores) * s;
    }
    if (l.gpu) {
      this.gpuSampled += s;
      for (const whose of WHOSE)
        for (const [kind, v] of Object.entries(l.gpu[whose])) this.engineOf(kind)[whose] += v * s;
    }
  }

  addSlow(...calls: Slow[]) {
    // Work, not waits and ages.
    const work = calls.filter((l) => l.cpu_ms !== undefined || l.span.startsWith('ui.'));
    const slowest = [...this.slow, ...work].sort((a, b) => b.wall_ms - a.wall_ms);
    this.slow = slowest.slice(0, SLOWEST);
  }

  /** The calls of the steps so named, wherever they ran. */
  calls(...names: string[]): Calls {
    const all = new Calls();
    for (const step of this.steps.values())
      // Named both, one inside the other would count twice.
      if (names.includes(step.name) && !names.includes(step.in)) all.add(step.calls);
    return all;
  }

  count(name: string): number {
    return this.counts.get(name) ?? 0;
  }

  private sceneOf(scene: string, panel: boolean): Scene {
    const none = () => ({ scene, panel, s: 0, sampled: 0, core: 0 });
    return entry(this.scenes, `${scene} ${panel}`, none);
  }

  private stepOf(parent: string, name: string): Step {
    const none = () => ({ name, in: parent, calls: new Calls() });
    return entry(this.steps, `${parent}>${name}`, none);
  }

  private engineOf(kind: string) {
    return entry(this.gpu, kind, () => ({ machine: 0, app: 0, webview: 0 }));
  }
}

/** Which windows count: all of them, unless it says. */
export interface Only {
  scene?: string;
  panel?: string;
}

/** Adds up one log's windows, those `only` asks for, in a tally for each of its matches that has any,
 * by its number in the log, from 1: a log lasts as long as the game's window, which TFT keeps from
 * one match to the next. */
export function tallyMatches(lines: Line[], only: Only = {}): Map<number, Tally> {
  const session = lines.find((l) => l.k === 'session');
  const windows = lines.filter((l) => l.k === 'window');
  const starts = lines
    .filter((l) => l.k === 'epoch')
    .filter((l) => l.new_match)
    .map((l) => l.t - (l.late_s ?? 0));
  const cores = session?.cores ?? 0;
  const spanMs = (session?.span_ns ?? 0) / 1e6;

  const tallies = new Map<number, Tally>();
  const tallyOf = (w: Window | undefined): Tally | undefined => {
    if (!w || (only.scene && sceneOf(w) !== only.scene)) return;
    if (only.panel && panelOf(w) !== only.panel) return;
    const match = 1 + starts.filter((t) => t <= w.t - w.s / 2).length;
    return entry(tallies, match, () => new Tally());
  };

  // The window whose line was last: its sums and counts come after it.
  let at = -1;
  for (const l of lines)
    switch (l.k) {
      case 'window':
        at++;
        tallyOf(l)?.addWindow(l);
        break;
      case 'sum': {
        // What the pages timed comes a window late.
        const late = l.span.startsWith('ui.') && at > 0;
        tallyOf(windows[late ? at - 1 : at])?.addSum(l, spanMs);
        break;
      }
      case 'count':
        tallyOf(windows[at])?.addCount(l);
        break;
      case 'slow':
        // Its time is when it began, which may be in the window before.
        tallyOf(windows.find((w) => w.t >= l.t))?.addSlow(l);
        break;
      case 'cpu':
        // It's of the time up to it, which may be of several windows.
        for (const w of windows) {
          const s = Math.min(l.t, w.t) - Math.max(l.t - l.s, w.t - w.s);
          if (s > 0) tallyOf(w)?.addSample(l, s, w, cores);
        }
    }

  const opened = new Map<string, unknown>(Object.entries(session ?? {}));
  const changed = lines
    .filter((l) => l.k === 'changed')
    .flatMap(({ k: _, t: __, ...now }) => Object.entries(now))
    .filter(([name, v]) => JSON.stringify(v) !== JSON.stringify(opened.get(name)))
    .map(([name]) => name);
  for (const tally of tallies.values()) {
    if (session) tally.sessions.push(session);
    tally.changed = new Set(changed);
  }
  return tallies;
}
