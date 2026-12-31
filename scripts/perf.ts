// Sums up performance logs (src-tauri/src/dev/perf.rs; what their lines hold: crates/perf/src/lib.rs):
// how long after a frame of the game things happen, what each decision costs, and where the CPU
// time went, by thread, by timed step and by what was on screen.
//
//   bun scripts/perf.ts [log or commit…] [--all] [--by match|commit|log|scene|panel]
//                       [--scene fight] [--panel open|closed] [--against log-or-commit] [--top 40]
//                       [--json]
//
// It takes paths of logs, and commits, each for every log of that build; by default the newest log
// in `perf` in data-dir.ts's folder. `--all` takes every log there. Several are added up as one.
// `--by` gives a row of the main numbers for each match, commit, log or scene, or for the planner panel
// open and closed. `--scene` counts only the windows with that scene ("off" for the lobby), `--panel`
// those with the panel open or closed; `--against` puts another's numbers beside these.
// `--json` prints it all for other tools: the report, or with `--by` a list of them.
//
// CPU is in percent of one core: 100 is a core kept busy. Only the whole machine's is of all its cores,
// and says how far two logs can be compared: a busy machine makes every step dearer. The GPU's is of one
// of its engines; what Windows spends putting the app's windows over the game isn't in the app's. A step's own cost leaves out the steps
// inside it, so the own costs add up without counting anything twice. Percentiles are of every call,
// to within 7%. Logs from before 2026-12-30 have none.

import { closeSync, existsSync, openSync, readdirSync, readFileSync, readSync } from 'node:fs';
import { basename, join } from 'node:path';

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
  max_ms: number;
  /** Its histogram: slot, count, slot, count… */
  h?: number[];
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
  /** Percent of all cores, whatever ran on them. */
  machine_pct?: number | null;
  /** Percent of an engine of the GPU, by its kind: of everything, and of the app's processes. */
  gpu?: Record<'machine' | 'app' | 'webview', Record<string, number>> | null;
}
/** The reader started over. */
interface Epoch {
  k: 'epoch';
  t: number;
  /** For a new match, which began up to `late_s` before this. */
  new_match?: boolean;
  late_s?: number;
}
type Session = { k: 'session' } & Record<string, unknown>;
/** The settings that costs hang on, changed while the log was open. */
type Changed = { k: 'changed'; t: number } & Record<string, unknown>;
export type Line = Session | Changed | Window | Sum | Slow | Count | Cpu | Epoch;

export const parse = parseJsonl<Line>;

const named = (name: string, tag?: string) => (tag ? `${name}:${tag}` : name);

// ---------------------------------------------------------------------------------------------
// Adding logs up

/** Where a histogram's slot starts, ms (crates/perf/src/spread.rs). */
export function slotStart(slot: number): number {
  const us = slot < 8 ? slot : (8 + (slot % 8)) * 2 ** (Math.floor(slot / 8) - 1);
  return us / 1000;
}
const slotMiddle = (slot: number) => (slotStart(slot) + slotStart(slot + 1)) / 2;

/** Everything one step did. */
interface Calls {
  n: number;
  wall: number;
  /** Null when only the clock was read. */
  cpu: number | null;
  self: number;
  max: number;
  slots: Map<number, number>;
}

/** The time below which `share` of the calls took; null when their log had no histogram. */
function percentile(c: Calls | undefined, share: number): number | null {
  if (!c?.slots.size) return null;
  const slots = [...c.slots].sort((a, b) => a[0] - b[0]);
  let left = share * slots.reduce((a, [, n]) => a + n, 0);
  for (const [slot, n] of slots) {
    left -= n;
    if (left <= 0) return Math.min(slotMiddle(slot), c.max);
  }
  return c.max;
}

/** The share of calls that took less than `ms`, percent. */
function within(c: Calls | undefined, ms: number): number | null {
  if (!c?.slots.size) return null;
  let [all, under] = [0, 0];
  for (const [slot, n] of c.slots) {
    all += n;
    if (slotMiddle(slot) < ms) under += n;
  }
  return (under / all) * 100;
}

/** How long something that comes at any time waits for the end of the gap it falls in, on average:
 * it falls in a long one more often. */
function untilNext(gaps: Calls | undefined): number | null {
  if (!gaps?.slots.size) return null;
  let [all, squares] = [0, 0];
  for (const [slot, n] of gaps.slots) {
    all += n * slotMiddle(slot);
    squares += n * slotMiddle(slot) ** 2;
  }
  return squares / (2 * all);
}

/** Percentages by name, each times the seconds it held. */
type Shares = Map<string, number>;
const add = <K>(to: Map<K, number>, key: K, n: number) => to.set(key, (to.get(key) ?? 0) + n);

/** Seconds, sampled seconds and core seconds of a scene, one way of the panel. */
interface Scene {
  scene: string;
  panel: boolean;
  s: number;
  sampled: number;
  core: number;
}

/** What some windows of some logs held, added up. */
export interface Tally {
  sessions: Session[];
  /** Of the logs' settings, those changed while they were open. */
  changed: Set<string>;
  s: number;
  /** By scene, with the panel closed and open. */
  scenes: Map<string, Scene>;
  /** By the step they ran in and their name. */
  steps: Map<string, Calls>;
  counts: Map<string, number>;
  sampled: number;
  processes: Shares;
  threads: Shares;
  memory: Shares;
  /** By "machine", "app" or "webview" and the engine: "app>3d". */
  gpu: Shares;
  /** The seconds the machine was sampled for, and percent of all its cores times those: of
   * everything, and of what isn't the app. */
  machine: { sampled: number; all: number; others: number };
  /** The seconds the GPU was. */
  gpuSampled: number;
  /** What the logger's own spans took, ms: each costs the log's `span_ns`. */
  spans: number;
  slow: Slow[];
}

const empty = (): Tally => ({
  sessions: [],
  changed: new Set(),
  s: 0,
  scenes: new Map(),
  steps: new Map(),
  counts: new Map(),
  sampled: 0,
  processes: new Map(),
  threads: new Map(),
  memory: new Map(),
  gpu: new Map(),
  machine: { sampled: 0, all: 0, others: 0 },
  gpuSampled: 0,
  spans: 0,
  slow: [],
});

/** Kept of the slowest calls. */
const SLOWEST = 20;
const slowest = (all: Slow[]) => all.sort((a, b) => b.wall_ms - a.wall_ms).slice(0, SLOWEST);

function addCalls(to: Map<string, Calls>, key: string, c: Calls) {
  const sum = to.get(key);
  if (!sum) {
    to.set(key, { ...c, slots: new Map(c.slots) });
    return;
  }
  sum.n += c.n;
  sum.wall += c.wall;
  sum.cpu = c.cpu === null ? sum.cpu : (sum.cpu ?? 0) + c.cpu;
  sum.self += c.self;
  sum.max = Math.max(sum.max, c.max);
  for (const [slot, n] of c.slots) add(sum.slots, slot, n);
}

/** A tally's entry for a scene, made when it has none. */
function sceneIn(t: Tally, scene: string, panel: boolean): Scene {
  const key = `${scene} ${panel}`;
  let at = t.scenes.get(key);
  if (!at) t.scenes.set(key, (at = { scene, panel, s: 0, sampled: 0, core: 0 }));
  return at;
}

function merge(all: Tally[]): Tally {
  const out = empty();
  for (const t of all) {
    out.sessions.push(...t.sessions);
    t.changed.forEach((c) => out.changed.add(c));
    out.s += t.s;
    out.sampled += t.sampled;
    out.spans += t.spans;
    for (const from of t.scenes.values()) {
      const to = sceneIn(out, from.scene, from.panel);
      to.s += from.s;
      to.sampled += from.sampled;
      to.core += from.core;
    }
    out.gpuSampled += t.gpuSampled;
    for (const of of ['sampled', 'all', 'others'] as const) out.machine[of] += t.machine[of];
    for (const [key, c] of t.steps) addCalls(out.steps, key, c);
    for (const of of ['counts', 'processes', 'threads', 'memory', 'gpu'] as const)
      for (const [name, n] of t[of]) add(out[of], name, n);
    out.slow = slowest([...out.slow, ...t.slow]);
  }
  return out;
}

/** Adds the `s` seconds of a sample that fall in window `w`. */
function addSample(t: Tally, l: Cpu, s: number, w: Window, cores: number) {
  t.sampled += s;
  const scene = sceneIn(t, sceneOf(w), w.panel);
  scene.sampled += s;
  scene.core += l.core_pct * s;
  for (const [to, from] of [
    [t.processes, l.processes],
    [t.threads, l.threads],
    [t.memory, l.memory_mb],
  ] as const)
    for (const [name, v] of Object.entries(from)) add(to, name, v * s);
  if (l.machine_pct != null && cores) {
    t.machine.sampled += s;
    t.machine.all += l.machine_pct * s;
    t.machine.others += Math.max(0, l.machine_pct - l.core_pct / cores) * s;
  }
  if (l.gpu) {
    t.gpuSampled += s;
    for (const [whose, engines] of Object.entries(l.gpu))
      for (const [engine, v] of Object.entries(engines)) add(t.gpu, `${whose}>${engine}`, v * s);
  }
}

const sceneOf = (w: Window) => w.scene ?? 'unknown';
const panelOf = (w: Window) => (w.panel ? 'open' : 'closed');

/** Which windows count: all of them, unless it says. */
export interface Only {
  scene?: string;
  panel?: string;
}

/** Adds up one log's windows, those `only` asks for, in a tally for each of its matches: a
 * log lasts as long as the game's window, which TFT keeps from one match to the next. */
export function matches(lines: Line[], only: Only = {}): Tally[] {
  const session = lines.find((l): l is Session => l.k === 'session');
  const starts = lines
    .filter((l): l is Epoch => l.k === 'epoch' && !!l.new_match)
    .map((l) => l.t - (l.late_s ?? 0));
  const windows = lines.filter((l): l is Window => l.k === 'window');
  const tallies = new Map<number, Tally>();
  const tallyOf = (w: Window): Tally | undefined => {
    if (only.scene && sceneOf(w) !== only.scene) return;
    if (only.panel && panelOf(w) !== only.panel) return;
    const match = starts.filter((t) => t <= w.t - w.s / 2).length;
    let tally = tallies.get(match);
    if (!tally) tallies.set(match, (tally = empty()));
    return tally;
  };
  // A window's sums and counts carry its end; slow calls fall somewhere in it, and a sample, which
  // is of the time up to it, may be of several. What the pages timed comes in a window late.
  const ends = new Map(windows.map((w, i) => [w.t, i]));
  const at = (t: number) => {
    let [from, to] = [0, windows.length];
    while (from < to) {
      const middle = (from + to) >> 1;
      if (windows[middle].t < t) from = middle + 1;
      else to = middle;
    }
    return from;
  };
  const cores = Number(session?.cores ?? 0);
  const spanMs = Number(session?.span_ns ?? 0) / 1e6;

  for (const l of lines) {
    if (l.k === 'window') {
      const tally = tallyOf(l);
      if (!tally) continue;
      tally.s += l.s;
      sceneIn(tally, sceneOf(l), l.panel).s += l.s;
    } else if (l.k === 'sum' || l.k === 'count') {
      const end = ends.get(l.t);
      if (end === undefined) continue;
      const late = l.k === 'sum' && l.span.startsWith('ui.') && end > 0;
      const tally = tallyOf(windows[late ? end - 1 : end]);
      if (!tally) continue;
      if (l.k === 'count') {
        add(tally.counts, named(l.name, l.tag), l.n);
        continue;
      }
      const slots = new Map<number, number>();
      for (let i = 0; i < (l.h?.length ?? 0); i += 2) slots.set(l.h![i], l.h![i + 1]);
      if (l.cpu_ms !== undefined) tally.spans += l.n * spanMs;
      addCalls(tally.steps, `${l.in ?? ''}>${named(l.span, l.tag)}`, {
        n: l.n,
        wall: l.wall_ms,
        cpu: l.cpu_ms ?? null,
        self: l.self_cpu_ms ?? 0,
        max: l.max_ms,
        slots,
      });
    } else if (l.k === 'cpu') {
      for (let i = at(l.t - l.s); i < windows.length; i++) {
        const w = windows[i];
        const s = Math.min(l.t, w.t) - Math.max(l.t - l.s, w.t - w.s);
        if (w.t - w.s >= l.t) break;
        const tally = tallyOf(w);
        if (tally && s > 0) addSample(tally, l, s, w, cores);
      }
    } else if (l.k === 'slow') {
      const w = windows.at(at(l.t));
      const tally = w && tallyOf(w);
      // Work, not waits and ages.
      if (tally && (l.cpu_ms !== undefined || l.span.startsWith('ui.'))) tally.slow.push(l);
    }
  }
  const changed = lines.filter((l): l is Changed => l.k === 'changed');
  const all = [...tallies].sort((a, b) => a[0] - b[0]).map(([, tally]) => tally);
  for (const tally of all) {
    if (session) tally.sessions.push(session);
    for (const { k: _, t: __, ...now } of changed)
      for (const [name, v] of Object.entries(now))
        if (JSON.stringify(v) !== JSON.stringify(session?.[name])) tally.changed.add(name);
    tally.slow = slowest(tally.slow);
  }
  return all;
}

// ---------------------------------------------------------------------------------------------
// The report

export interface Step {
  /** "lane.read:board", and the step it ran in. */
  name: string;
  in: string;
  n: number;
  perS: number;
  /** Percent of one core, without the steps inside it and with them; null when only timed. */
  own: number | null;
  all: number | null;
  /** CPU time of one call, ms, with the steps inside it. */
  each: number | null;
  /** Share of the time it was running, on average: over 100 runs on several threads at once. */
  busy: number;
  p50: number | null;
  p95: number | null;
  max: number;
}

/** A region of the screen, as the features get it. */
export interface Region {
  name: string;
  /** Readings that reached the state a second, and looks that found it unchanged. */
  read: number;
  same: number;
  /** Of the readings made because it looked different, how many gave the same value, percent. */
  forNothing: number | null;
  /** Cuts a newer one replaced before they were read, a second. */
  overtaken: number;
  /** From the capture of a frame to its reading in the state. */
  toState: [number | null, number | null];
  /** From the first frame that showed a new value to the features being told. */
  toFeatures: [number | null, number | null];
  /** How old it was each time the features were told: 5 times a second. */
  age: [number | null, number | null];
  /** Where the time from a change to the features goes, on average, ms. */
  split: Split;
  /** Readings not trusted at first, those a second one bore out, and how long after, ms. */
  doubted: number;
  seconded: number;
  secondedMs: number | null;
}

/** Averages, as they add up where percentiles don't. */
export interface Split {
  /** From the change to the next look at the frame, if changes come at any time. */
  look: number | null;
  /** From the frame's capture to the cut in its lane: the copy, the gate and the cutting. */
  cut: number | null;
  /** In the lane, until it's free. */
  lane: number | null;
  read: number | null;
  /** In the state, until the features next look at it. */
  tick: number | null;
}

export interface Report {
  sessions: Session[];
  changed: string[];
  /** Seconds covered. */
  s: number;
  core: number;
  /** The numbers to steer by; null for what a log hasn't got. */
  main: Record<string, number | null>;
  regions: Region[];
  processes: [string, number][];
  threads: [string, number][];
  memory: [string, number][];
  /** The core is null for a scene too short to have been sampled. */
  scenes: { scene: string; panel: boolean; s: number; core: number | null }[];
  /** What each kind of the GPU's engines was busy with, percent. */
  gpu: { engine: string; machine: number; app: number; webview: number }[];
  steps: Step[];
  counts: { name: string; n: number; perS: number }[];
  slow: Slow[];
}

/** The main numbers: what each is called, and how many digits it's worth. */
const MAIN: Record<string, [string, number]> = {
  game_fps: ['Game frames a second (120 at most)', 0],
  shop_fps: ['Shop reads a second', 1],
  shop_on_time_pct: ['Shop reads done within a frame of their rate, %', 1],
  shop_gap_p95_ms: ['Between two shop frames, p95 ms', 1],
  shop_gap_after_look_p95_ms: ['… just after a look at the whole frame, p95 ms', 1],
  shop_overtaken_pct: ['Shop frames a newer one replaced unread, %', 1],
  look_p50_ms: ['A look at the whole frame, on the capture thread, p50 ms', 1],
  look_p95_ms: ['A look at the whole frame, on the capture thread, p95 ms', 1],
  outline_sent_p50_ms: ['Frame captured → outline sent, p50 ms', 1],
  outline_sent_p95_ms: ['Frame captured → outline sent, p95 ms', 1],
  outline_painted_p50_ms: ['Frame captured → outline painted, p50 ms', 1],
  outline_painted_p95_ms: ['Frame captured → outline painted, p95 ms', 1],
  change_to_outline_p50_ms: ['Cards start to change → outline sent, p50 ms', 0],
  change_to_outline_p95_ms: ['Cards start to change → outline sent, p95 ms', 0],
  roll_to_names_p50_ms: ['Roll starts → all names out, p50 ms', 0],
  roll_to_names_p95_ms: ['Roll starts → all names out, p95 ms', 0],
  board_age_p50_ms: ['Age of the board as features get it, p50 ms', 0],
  board_age_p95_ms: ['Age of the board as features get it, p95 ms', 0],
  core_pct: ['CPU, % of a core', 1],
  core_home_pct: ['… while planning, the panel closed', 1],
  core_fight_pct: ['… in fights, the panel closed', 1],
  core_off_pct: ['… with no match on, the panel closed', 1],
  core_panel_pct: ['… whenever the panel is open', 1],
  others_pct: ['The rest of the machine, the game included, % of all cores', 1],
  gpu_pct: ['GPU drawing, % of the time', 2],
  gpu_all_pct: ['… for every program, the game included', 0],
  shop_read_cpu_ms: ['A look at the shop, CPU ms', 3],
  shop_names_cpu_ms: ['Reading its names, CPU ms without the OCR', 2],
  ocr_cpu_ms: ['A piece of text through OCR, CPU ms at most', 2],
  board_read_cpu_ms: ['A board read, CPU ms', 2],
  unit_look_cpu_ms: ['A unit looked at by the network, CPU ms', 3],
  unit_looks_per_s: ['Units looked at a second', 1],
  unit_looks_reused_pct: ['Looks saved, as the unit was the same, %', 0],
  unit_to_name_p50_ms: ['A unit comes → it has a name, p50 ms', 0],
  unit_to_name_p95_ms: ['A unit comes → it has a name, p95 ms', 0],
  units_named_at_once_pct: ['Units named by their first look, %', 0],
  logger_pct: ['Logging itself, % of a core', 2],
};

export function report(t: Tally): Report {
  // Milliseconds of `s` seconds, as a percent.
  const percent = (ms: number) => ms / (t.s * 10);
  const averages = (of: Shares, over: number) =>
    [...of]
      .map(([name, v]): [string, number] => [name, v / (over || 1)])
      .sort((a, b) => b[1] - a[1]);
  /** A step wherever it ran. */
  const anywhere = (...names: string[]): Calls | undefined => {
    const one = new Map<string, Calls>();
    for (const [key, c] of t.steps) {
      const [parent, name] = split(key);
      // Named both, one inside the other would count twice.
      if (names.includes(name) && !names.includes(parent)) addCalls(one, '', c);
    }
    return one.get('');
  };
  const spread = (...names: string[]): [number | null, number | null] => {
    const c = anywhere(...names);
    return [percentile(c, 0.5), percentile(c, 0.95)];
  };
  const each = (...names: string[]) => {
    const c = anywhere(...names);
    return c && c.cpu !== null ? c.cpu / c.n : null;
  };
  const mean = (name: string) => {
    const c = anywhere(name);
    return c ? c.wall / c.n : null;
  };
  const share = (n: number, of: number) => (of ? (n / of) * 100 : null);
  const count = (name: string) => t.counts.get(name) ?? 0;
  // The capture rests while there's no match, and that says nothing of its pace.
  const awake = t.s - (anywhere('capture.rest')?.wall ?? 0) / 1000;
  const awakePerS = (n: number | undefined) => (n === undefined || awake < 1 ? null : n / awake);

  const core = [...t.scenes.values()].reduce((a, s) => a + s.core, 0) / (t.sampled || 1);
  const coreOf = (is: (s: Scene) => boolean) => {
    const of = [...t.scenes.values()].filter(is);
    const sampled = of.reduce((a, s) => a + s.sampled, 0);
    return sampled ? of.reduce((a, s) => a + s.core, 0) / sampled : null;
  };
  const closed = (scene: string) => coreOf((s) => s.scene === scene && !s.panel);
  const engine = (whose: string, kind: string) =>
    (t.gpu.get(`${whose}>${kind}`) ?? 0) / (t.gpuSampled || 1);
  const [sent, painted, change, roll, board, look, toName] = [
    spread('marks.capture_to_sent:shown'),
    spread('ui.paint:overlay shown painted'),
    spread('marks.change_to_shown'),
    spread('shop.change_to_names:roll'),
    spread('state.age:board'),
    spread('capture.look'),
    spread('unit.to_name:looks', 'unit.to_name:shop', 'unit.to_name:list'),
  ];
  const named = [...t.counts].filter(([name]) => name.startsWith('unit.looks_to_name:'));
  const [overtaken, shopReads] = [count('shop.overtaken'), anywhere('shop')?.n ?? 0];
  const looks = anywhere('sight.look')?.n ?? 0;
  const looked = looks + count('sight.same');
  const texts = anywhere('ocr')?.n;
  const rates = new Set(t.sessions.map((s) => Number(s.shop_fps)));
  const rate = rates.size === 1 && !t.changed.has('shop_fps') ? [...rates][0] : NaN;
  const own = [...t.steps].filter(([key]) => split(key)[1].startsWith('perf.'));
  const main: Report['main'] = {
    game_fps: awakePerS(t.counts.get('capture.callback:shop')),
    shop_fps: awakePerS(anywhere('shop')?.n),
    shop_on_time_pct: rate ? within(anywhere('shop'), 1000 / rate) : null,
    shop_gap_p95_ms: spread('capture.gap:alone', 'capture.gap:after a look')[1],
    shop_gap_after_look_p95_ms: spread('capture.gap:after a look')[1],
    shop_overtaken_pct: share(overtaken, overtaken + shopReads),
    look_p50_ms: look[0],
    look_p95_ms: look[1],
    outline_sent_p50_ms: sent[0],
    outline_sent_p95_ms: sent[1],
    outline_painted_p50_ms: painted[0],
    outline_painted_p95_ms: painted[1],
    change_to_outline_p50_ms: change[0],
    change_to_outline_p95_ms: change[1],
    roll_to_names_p50_ms: roll[0],
    roll_to_names_p95_ms: roll[1],
    board_age_p50_ms: board[0],
    board_age_p95_ms: board[1],
    core_pct: t.sampled ? core : null,
    core_home_pct: closed('home'),
    core_fight_pct: closed('fight'),
    core_off_pct: closed('off'),
    core_panel_pct: coreOf((s) => s.panel),
    others_pct: t.machine.sampled ? t.machine.others / t.machine.sampled : null,
    gpu_pct: t.gpuSampled ? engine('app', '3d') + engine('webview', '3d') : null,
    gpu_all_pct: t.gpuSampled ? engine('machine', '3d') : null,
    shop_read_cpu_ms: each('shop.read'),
    shop_names_cpu_ms: each('shop.names', 'shop.check'),
    // The engine runs on the system's pool, whose threads have no name; so does a little else.
    ocr_cpu_ms:
      texts && t.sampled && t.threads.has('unnamed')
        ? ((t.threads.get('unnamed') ?? 0) / t.sampled) * 10 * (t.s / texts)
        : null,
    board_read_cpu_ms: each('lane.read:board'),
    unit_look_cpu_ms: each('sight.look'),
    unit_looks_per_s: looks ? looks / t.s : null,
    unit_looks_reused_pct: looks ? (count('sight.same') / looked) * 100 : null,
    unit_to_name_p50_ms: toName[0],
    unit_to_name_p95_ms: toName[1],
    units_named_at_once_pct: share(
      count('unit.looks_to_name:1'),
      named.reduce((a, [, n]) => a + n, 0)
    ),
    logger_pct: t.spans ? percent(t.spans + own.reduce((a, [, c]) => a + c.self, 0)) : null,
  };

  const regions = [...t.steps.keys()]
    .map((key) => split(key)[1])
    .filter((name) => name.startsWith('state.read:'))
    .map((name) => name.slice('state.read:'.length));
  return {
    sessions: t.sessions,
    changed: [...t.changed],
    s: t.s,
    core,
    main,
    regions: [...new Set(regions)]
      .map((name) => ({
        name,
        read: (anywhere(`state.read:${name}`)?.n ?? 0) / t.s,
        same: count(`lane.unchanged:${name}`) / t.s,
        forNothing: share(count(`lane.moved_for_nothing:${name}`), count(`lane.moved:${name}`)),
        overtaken: count(`lane.overtaken:${name}`) / t.s,
        toState: spread(`state.read:${name}`),
        toFeatures: spread(`state.told:${name}`),
        age: spread(`state.age:${name}`),
        split: {
          // The shop is read by its own thread, from its own frames.
          look: name === 'shop' ? null : untilNext(anywhere('capture.look_gap')),
          cut: mean(`lane.given:${name}`),
          lane: mean(`lane.wait:${name}`),
          read: mean(`lane.read:${name}`),
          tick: mean(`state.waited:${name}`),
        },
        doubted: count(`state.doubted:${name}`),
        seconded: anywhere(`state.seconded:${name}`)?.n ?? 0,
        secondedMs: mean(`state.seconded:${name}`),
      }))
      .sort((a, b) => b.read + b.same - a.read - a.same),
    processes: averages(t.processes, t.sampled),
    threads: averages(t.threads, t.sampled),
    memory: averages(t.memory, t.sampled),
    scenes: [...t.scenes.values()]
      .map((at) => ({ ...at, core: at.sampled ? at.core / at.sampled : null }))
      .map(({ scene, panel, s, core }) => ({ scene, panel, s, core }))
      .sort((a, b) => b.s - a.s),
    gpu: [...new Set([...t.gpu.keys()].map((key) => split(key)[1]))]
      .map((kind) => ({
        engine: kind,
        machine: engine('machine', kind),
        app: engine('app', kind),
        webview: engine('webview', kind),
      }))
      .sort((a, b) => b.app + b.webview - a.app - a.webview || b.machine - a.machine),
    steps: [...t.steps]
      .map(([key, c]) => ({
        name: split(key)[1],
        in: split(key)[0],
        n: c.n,
        perS: c.n / t.s,
        own: c.cpu === null ? null : percent(c.self),
        all: c.cpu === null ? null : percent(c.cpu),
        each: c.cpu === null ? null : c.cpu / c.n,
        busy: percent(c.wall),
        p50: percentile(c, 0.5),
        p95: percentile(c, 0.95),
        max: c.max,
      }))
      .sort((a, b) => (b.own ?? -1) - (a.own ?? -1) || b.busy - a.busy),
    counts: [...t.counts]
      .map(([name, n]) => ({ name, n, perS: n / t.s }))
      .sort((a, b) => a.name.localeCompare(b.name)),
    slow: t.slow,
  };
}

/** A step's parent and its own name, from its key. */
function split(key: string): [string, string] {
  const at = key.indexOf('>');
  return [key.slice(0, at), key.slice(at + 1)];
}

/** One log's report. */
export const summarize = (lines: Line[], only?: Only) => report(merge(matches(lines, only)));

// ---------------------------------------------------------------------------------------------
// On the terminal

const f = (v: number | null | undefined, digits = 2) => (v == null ? '-' : v.toFixed(digits));

/** Columns lined up, the first on the left and the rest on the right. */
export function table(head: string[], rows: string[][]): string {
  const widths = head.map((h, i) => Math.max(h.length, ...rows.map((r) => r[i].length)));
  return [head, ...rows]
    .map((r) => r.map((c, i) => (i ? c.padStart(widths[i]) : c.padEnd(widths[i]))).join('  '))
    .map((l) => `  ${l.trimEnd()}`)
    .join('\n');
}

/** What the logs' first lines say, each value once. */
function about(r: Report): string {
  const values = new Map<string, Set<string>>();
  for (const { k: _, ...session } of r.sessions)
    for (const [name, v] of Object.entries(session)) {
      const all = values.get(name) ?? new Set();
      values.set(name, all.add(Array.isArray(v) ? v.join('x') : String(v)));
    }
  return [...values]
    .map(([name, all]) => {
      const some =
        [...all].slice(0, 5).join(', ') + (all.size > 5 ? ` and ${all.size - 5} more` : '');
      return `${name} ${some}${r.changed.includes(name) ? ' (changed since)' : ''}`;
    })
    .join(' · ');
}

export function render(r: Report, top: number, against?: Report): string {
  const out: string[] = [about(r)];
  const section = (title: string, head: string[], rows: string[][]) => {
    if (rows.length) out.push(`\n${title}\n${table(head, rows)}`);
  };
  out.push(
    `${(r.s / 60).toFixed(1)} min; ${f(r.core, 1)}% of one core on average` +
      (against ? ` (was ${f(against.core, 1)}%)` : '')
  );
  section(
    'The main numbers',
    ['', 'now', ...(against ? ['was'] : [])],
    Object.entries(MAIN)
      .filter(([name]) => r.main[name] != null || against?.main[name] != null)
      .map(([name, [title, digits]]) => [
        title,
        f(r.main[name], digits),
        ...(against ? [f(against.main[name], digits)] : []),
      ])
  );
  const pair = (of: [number | null, number | null]) => [f(of[0], 0), f(of[1], 0)];
  section(
    'Parts of the screen, ms at p50 and p95: capture → state, change → features, and age as features get it',
    ['part', 'read/s', 'same/s', 'late/s', 'in vain %'].concat(
      ['state', 'p95', 'told', 'p95', 'age', 'p95'] //
    ),
    r.regions.map((p) => [
      p.name,
      f(p.read, 1),
      f(p.same, 1),
      f(p.overtaken, 1),
      f(p.forNothing, 0),
      ...pair(p.toState),
      ...pair(p.toFeatures),
      ...pair(p.age),
    ])
  );
  section(
    'Where the time from a change to the features goes, ms on average; and readings doubted at first',
    ['part', 'next look', 'copy, cut', 'in lane', 'read', 'tick', 'in all'].concat(
      ['doubted', 'borne out', 'after ms'] //
    ),
    r.regions
      .filter((p) => p.split.read !== null)
      .map((p) => {
        const parts = [p.split.look, p.split.cut, p.split.lane, p.split.read, p.split.tick];
        const all = parts.reduce<number>((a, ms) => a + (ms ?? 0), 0);
        return [p.name, ...[...parts, all].map((ms) => f(ms, 0))].concat(
          [String(p.doubted), String(p.seconded), f(p.secondedMs, 0)] //
        );
      })
  );
  const sceneKey = (s: Report['scenes'][number]) => (s.panel ? `${s.scene}, panel open` : s.scene);
  const scenesBefore = new Map(against?.scenes.map((s) => [sceneKey(s), s.core]));
  section(
    'By scene',
    ['scene', 'min', 'core %', ...(against ? ['was %'] : [])],
    r.scenes.map((s) => [
      sceneKey(s),
      f(s.s / 60, 1),
      f(s.core, 1),
      ...(against ? [f(scenesBefore.get(sceneKey(s)), 1)] : []),
    ])
  );
  section(
    'The GPU, % of the time each kind of engine was busy',
    ['engine', 'the app', 'its windows', 'everything'],
    r.gpu.map((g) => [g.engine, f(g.app), f(g.webview), f(g.machine)])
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
      'CPU ms',
      'p50 ms',
      'p95 ms',
      'max ms'
    ),
    cost.slice(0, top).map((s) => {
      const was = before.get(`${s.in}>${s.name}`)?.own;
      const row = [s.name, s.in, f(s.perS, 1), f(s.own), ...(against ? [f(was)] : []), f(s.all)];
      return row.concat(f(s.each, 3), f(s.p50), f(s.p95), f(s.max, 1));
    })
  );
  section(
    'Waits, and what the windows timed (clock time only)',
    ['step', 'calls/s', 'busy %', 'p50 ms', 'p95 ms', 'max ms'],
    r.steps
      .filter((s) => s.own === null && !s.name.startsWith('state.'))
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
    r.slow.map((s) => [
      named(s.span, s.tag),
      s.in ?? '',
      f(s.t, 1),
      f(s.wall_ms, 1),
      f(s.cpu_ms, 1),
      s.px?.join('x') ?? '',
      s.thread,
    ])
  );
  return out.join('\n');
}

/** The main numbers that `--by` has a column for. */
const COLUMNS: Record<string, string> = {
  game_fps: 'game fps',
  shop_fps: 'shop/s',
  shop_on_time_pct: 'on time %',
  outline_sent_p95_ms: 'sent p95',
  outline_painted_p95_ms: 'painted p95',
  change_to_outline_p95_ms: 'change p95',
  roll_to_names_p95_ms: 'roll p95',
  board_age_p95_ms: 'board age p95',
  shop_read_cpu_ms: 'shop CPU ms',
  board_read_cpu_ms: 'board CPU ms',
  core_pct: 'core %',
  others_pct: 'rest of PC %',
  gpu_pct: 'GPU %',
};

/** How often each part of the screen is read, of how often it's looked at, a second. */
export function reads(by: string, groups: [string, Report][]): string {
  const parts = [...new Set(groups.flatMap(([, r]) => r.regions.map((p) => p.name)))];
  return table(
    [by, ...parts],
    groups.map(([name, r]) => [
      name,
      ...parts.map((part) => {
        const p = r.regions.find((p) => p.name === part);
        return p ? `${f(p.read, 1)}/${f(p.read + p.same, 1)}` : '-';
      }),
    ])
  );
}

/** A row for each of `groups`, oldest first. */
export function trend(by: string, groups: [string, Report][]): string {
  const columns = Object.entries(COLUMNS);
  const digits = (name: string) => MAIN[name][1];
  return table(
    [by, 'min', ...columns.map(([, head]) => head)],
    groups.map(([name, r]) => [
      name,
      f(r.s / 60, 0),
      ...columns.map(([column]) => f(r.main[column], digits(column))),
    ])
  );
}

// ---------------------------------------------------------------------------------------------

const BY = ['match', 'commit', 'log', 'scene', 'panel'];
const PANEL = ['closed', 'open'];

/** A log's first line, which says what ran: the rest is megabytes. */
function firstLine(path: string): string {
  const file = openSync(path, 'r');
  const start = Buffer.alloc(4096);
  const n = readSync(file, start);
  closeSync(file);
  return start.toString('utf8', 0, n).split('\n', 1)[0];
}

function main() {
  const args = process.argv.slice(2);
  const option = (name: string) => {
    const at = args.indexOf(`--${name}`);
    return at < 0 ? undefined : args.splice(at, 2)[1];
  };
  const flag = (name: string) => {
    const at = args.indexOf(`--${name}`);
    return at >= 0 && !!args.splice(at, 1);
  };
  const fail = (why: string): never => {
    console.error(why);
    process.exit(1);
  };
  const [scene, panel, against, top, by] = ['scene', 'panel', 'against', 'top', 'by'].map(option);
  const [all, json] = [flag('all'), flag('json')];
  if (by && !BY.includes(by)) fail(`--by takes ${BY.join(', ')}`);
  if (panel && !PANEL.includes(panel)) fail(`--panel takes ${PANEL.join(', ')}`);

  const dir = join(DATA_DIR, 'perf');
  const names = existsSync(dir) ? readdirSync(dir).filter((n) => n.endsWith('.jsonl')) : [];
  const logs = names.sort().map((n) => join(dir, n));
  const load = (path: string) => parse(readFileSync(path, 'utf8'));
  const commitOf = (lines: Line[]) => {
    const commit = lines.find((l): l is Session => l.k === 'session')?.commit;
    return typeof commit === 'string' ? commit : 'unknown';
  };
  /** The logs an argument stands for. */
  const find = (what: string): string[] => {
    if (existsSync(what)) return [what];
    const built = logs.filter((path) => commitOf(parse(firstLine(path))).startsWith(what));
    return built.length ? built : fail(`No log at ${what}, nor of a commit called that.`);
  };
  /** Each log's matches, one log in memory at a time. */
  const read = (paths: string[]) =>
    paths.flatMap((path) => {
      const lines = load(path);
      const found = lines.filter((l): l is Window => l.k === 'window').map(sceneOf);
      const scenes = by === 'scene' && !scene ? [...new Set(found)] : [scene];
      const panels = by === 'panel' && !panel ? PANEL : [panel];
      const each = scenes.flatMap((scene) => panels.map((panel) => ({ scene, panel })));
      return each.flatMap((only) =>
        matches(lines, only).map((tally, i) => ({
          log: basename(path, '.jsonl'),
          commit: commitOf(lines),
          match: `${basename(path, '.jsonl')} #${i + 1}`,
          scene: only.scene ?? '',
          panel: only.panel ?? '',
          tally,
        }))
      );
    });

  const paths = all ? logs : args.length ? [...new Set(args.flatMap(find))] : logs.slice(-1);
  if (!paths.length)
    fail(`No log in ${dir}: turn on Enable performance logging in Settings and play a game.`);
  const parts = read(paths);
  if (!parts.some((p) => p.tally.s)) fail(`${paths.join(', ')}: no such windows.`);

  if (by) {
    const groups = new Map<string, Tally[]>();
    for (const part of parts) {
      // A lobby isn't a match, nor is what came before the reader's first look.
      const played = [...part.tally.scenes.values()].some(
        ({ scene }) => scene !== 'off' && scene !== 'unknown'
      );
      if (by === 'match' && !played) continue;
      const name = part[by as 'match' | 'commit' | 'log' | 'scene' | 'panel'];
      groups.set(name, [...(groups.get(name) ?? []), part.tally]);
    }
    const reports = [...groups].map(([name, t]): [string, Report] => [name, report(merge(t))]);
    if (json) console.log(JSON.stringify(reports.map(([name, r]) => ({ [by]: name, ...r }))));
    else {
      console.log(trend(by, reports));
      console.log(`\nReads of looks a second\n${reads(by, reports)}`);
    }
    return;
  }
  const now = report(merge(parts.map((p) => p.tally)));
  const was = against ? report(merge(read(find(against)).map((p) => p.tally))) : undefined;
  if (json) {
    console.log(JSON.stringify(was ? { now, was } : now));
    return;
  }
  console.log(
    paths.length > 3 ? `${paths.length} logs, ${paths[0]} to ${paths.at(-1)}` : paths.join('\n')
  );
  console.log(render(now, Number(top ?? 40), was));
}

if (import.meta.main) main();
