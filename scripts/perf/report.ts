import type { Calls } from './calls';
import type { Session, Slow } from './log';
import type { Tally } from './tally';

/** What a tally comes to. `--json` prints it, so its names are other tools' too. */
export interface Report {
  sessions: Session[];
  /** Of their settings, those changed while a log was open. */
  changed: string[];
  /** Seconds covered. */
  s: number;
  core: number;
  main: Main;
  regions: Region[];
  processes: [name: string, pct: number][];
  threads: [name: string, pct: number][];
  memory: [name: string, mb: number][];
  /** The core is null for a scene too short to have been sampled. */
  scenes: { scene: string; panel: boolean; s: number; core: number | null }[];
  /** What each kind of the GPU's engines was busy with, percent. */
  gpu: { engine: string; machine: number; app: number; webview: number }[];
  steps: Step[];
  counts: { name: string; n: number; perS: number }[];
  slow: Slow[];
}

/** The numbers to steer by; null for what a log hasn't got. */
export type Main = ReturnType<typeof mainNumbers>;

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

export type Spread = [p50: number | null, p95: number | null];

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
  toState: Spread;
  /** From the first frame that showed a new value to the features being told. */
  toFeatures: Spread;
  /** How old it was each time the features were told: 5 times a second. */
  age: Spread;
  /** Where the time from a change to the features goes, ms: averages, as those add up where
   * percentiles don't. */
  split: {
    /** From the change to the next look at the frame, if changes come at any time. */
    look: number | null;
    /** From the frame's capture to the cut in its lane: the copy, the gate and the cutting. */
    cut: number | null;
    /** In the lane, until it's free. */
    lane: number | null;
    read: number | null;
    /** In the state, until the features next look at it. */
    tick: number | null;
  };
  /** Readings not trusted at first, those a second one bore out, and how long after, ms. */
  doubted: number;
  seconded: number;
  secondedMs: number | null;
}

const spread = (c: Calls): Spread => [c.p50, c.p95];
const share = (n: number, of: number) => (of ? (n / of) * 100 : null);
/** Milliseconds of a tally's time, as a percent. */
const percent = (ms: number, t: Tally) => ms / (t.s * 10);

export function report(t: Tally): Report {
  return {
    sessions: t.sessions,
    changed: [...t.changed],
    s: t.s,
    core: coreOf(t),
    main: mainNumbers(t),
    regions: regions(t),
    processes: averages(t.processes, t.sampled),
    threads: averages(t.threads, t.sampled),
    memory: averages(t.memory, t.sampled),
    scenes: [...t.scenes.values()]
      .map(({ scene, panel, s, sampled, core }) => {
        return { scene, panel, s, core: sampled ? core / sampled : null };
      })
      .sort((a, b) => b.s - a.s),
    gpu: [...t.gpu.keys()]
      .map((engine) => ({ engine, ...busy(t, engine) }))
      .sort((a, b) => b.app + b.webview - a.app - a.webview || b.machine - a.machine),
    steps: steps(t),
    counts: [...t.counts]
      .map(([name, n]) => ({ name, n, perS: n / t.s }))
      .sort((a, b) => a.name.localeCompare(b.name)),
    slow: t.slow,
  };
}

function averages(sums: Map<string, number>, seconds: number): [string, number][] {
  return [...sums]
    .map(([name, v]): [string, number] => [name, v / (seconds || 1)])
    .sort((a, b) => b[1] - a[1]);
}

/** Percent of a core over all the scenes. */
function coreOf(t: Tally): number {
  return [...t.scenes.values()].reduce((a, s) => a + s.core, 0) / (t.sampled || 1);
}

/** Percent of a core over the scenes asked for; null when none was sampled. */
function coreIn(t: Tally, scene: string | null, panel: boolean): number | null {
  const those = [...t.scenes.values()].filter(
    (s) => s.panel === panel && (scene === null || s.scene === scene)
  );
  const sampled = those.reduce((a, s) => a + s.sampled, 0);
  return sampled ? those.reduce((a, s) => a + s.core, 0) / sampled : null;
}

/** How busy a kind of the GPU's engines was, percent. */
function busy(t: Tally, engine: string) {
  const { machine = 0, app = 0, webview = 0 } = t.gpu.get(engine) ?? {};
  const seconds = t.gpuSampled || 1;
  return { machine: machine / seconds, app: app / seconds, webview: webview / seconds };
}

function mainNumbers(t: Tally) {
  // The capture rests while there's no match, and that says nothing of its pace.
  const awake = t.s - t.calls('capture.rest').wall / 1000;
  const paceOf = (n: number) => (n && awake >= 1 ? n / awake : null);

  const shop = t.calls('shop');
  const rates = new Set(t.sessions.map((s) => Number(s.shop_fps)));
  const rate = rates.size === 1 && !t.changed.has('shop_fps') ? [...rates][0] : NaN;
  const overtaken = t.count('shop.overtaken');
  const look = t.calls('capture.look');
  const sent = t.calls('marks.capture_to_sent:shown');
  const painted = t.calls('ui.paint:overlay shown painted');
  const change = t.calls('marks.change_to_shown');
  const roll = t.calls('shop.change_to_names:roll');
  const board = t.calls('state.age:board');

  const drawing = busy(t, '3d');
  const texts = t.calls('ocr').n;
  const unnamed = t.threads.get('unnamed');
  const unitLook = t.calls('sight.look');
  const same = t.count('sight.same');
  const toName = t.calls('unit.to_name:looks', 'unit.to_name:shop', 'unit.to_name:list');
  const named = [...t.counts].filter(([name]) => name.startsWith('unit.looks_to_name:'));
  const logging = [...t.steps.values()].filter((s) => s.name.startsWith('perf.'));

  return {
    game_fps: paceOf(t.count('capture.callback:shop')),
    shop_fps: paceOf(shop.n),
    shop_on_time_pct: rate ? shop.within(1000 / rate) : null,
    shop_gap_p95_ms: t.calls('capture.gap:alone', 'capture.gap:after a look').p95,
    shop_gap_after_look_p95_ms: t.calls('capture.gap:after a look').p95,
    shop_overtaken_pct: share(overtaken, overtaken + shop.n),
    look_p50_ms: look.p50,
    look_p95_ms: look.p95,
    outline_sent_p50_ms: sent.p50,
    outline_sent_p95_ms: sent.p95,
    outline_painted_p50_ms: painted.p50,
    outline_painted_p95_ms: painted.p95,
    change_to_outline_p50_ms: change.p50,
    change_to_outline_p95_ms: change.p95,
    roll_to_names_p50_ms: roll.p50,
    roll_to_names_p95_ms: roll.p95,
    board_age_p50_ms: board.p50,
    board_age_p95_ms: board.p95,
    core_pct: t.sampled ? coreOf(t) : null,
    core_home_pct: coreIn(t, 'home', false),
    core_fight_pct: coreIn(t, 'fight', false),
    core_off_pct: coreIn(t, 'off', false),
    core_panel_pct: coreIn(t, null, true),
    others_pct: t.machineSampled ? t.others / t.machineSampled : null,
    gpu_pct: t.gpuSampled ? drawing.app + drawing.webview : null,
    gpu_all_pct: t.gpuSampled ? drawing.machine : null,
    shop_read_cpu_ms: t.calls('shop.read').cpuEach,
    shop_names_cpu_ms: t.calls('shop.names', 'shop.check').cpuEach,
    // The engine runs on the system's pool, whose threads have no name; so does a little else.
    ocr_cpu_ms:
      texts && t.sampled && unnamed !== undefined
        ? (unnamed / t.sampled) * 10 * (t.s / texts)
        : null,
    board_read_cpu_ms: t.calls('lane.read:board').cpuEach,
    unit_look_cpu_ms: unitLook.cpuEach,
    unit_looks_per_s: unitLook.n ? unitLook.n / t.s : null,
    unit_looks_reused_pct: unitLook.n ? share(same, unitLook.n + same) : null,
    unit_to_name_p50_ms: toName.p50,
    unit_to_name_p95_ms: toName.p95,
    units_named_at_once_pct: share(
      t.count('unit.looks_to_name:1'),
      named.reduce((a, [, n]) => a + n, 0)
    ),
    logger_pct: t.timing
      ? percent(t.timing + logging.reduce((a, s) => a + s.calls.self, 0), t)
      : null,
  };
}

function regions(t: Tally): Region[] {
  const readings = [...t.steps.values()].filter((s) => s.name.startsWith('state.read:'));
  const names = new Set(readings.map((s) => s.name.slice('state.read:'.length)));
  return [...names]
    .map((name) => {
      const read = t.calls(`state.read:${name}`);
      const seconded = t.calls(`state.seconded:${name}`);
      return {
        name,
        read: read.n / t.s,
        same: t.count(`lane.unchanged:${name}`) / t.s,
        forNothing: share(t.count(`lane.moved_for_nothing:${name}`), t.count(`lane.moved:${name}`)),
        overtaken: t.count(`lane.overtaken:${name}`) / t.s,
        toState: spread(read),
        toFeatures: spread(t.calls(`state.told:${name}`)),
        age: spread(t.calls(`state.age:${name}`)),
        split: {
          // The shop is read by its own thread, from its own frames.
          look: name === 'shop' ? null : t.calls('capture.look_gap').untilNext(),
          cut: t.calls(`lane.given:${name}`).wallEach,
          lane: t.calls(`lane.wait:${name}`).wallEach,
          read: t.calls(`lane.read:${name}`).wallEach,
          tick: t.calls(`state.waited:${name}`).wallEach,
        },
        doubted: t.count(`state.doubted:${name}`),
        seconded: seconded.n,
        secondedMs: seconded.wallEach,
      };
    })
    .sort((a, b) => b.read + b.same - a.read - a.same);
}

function steps(t: Tally): Step[] {
  return [...t.steps.values()]
    .map(({ name, in: parent, calls: c }) => ({
      name,
      in: parent,
      n: c.n,
      perS: c.n / t.s,
      own: c.cpu === null ? null : percent(c.self, t),
      all: c.cpu === null ? null : percent(c.cpu, t),
      each: c.cpuEach,
      busy: percent(c.wall, t),
      p50: c.p50,
      p95: c.p95,
      max: c.max,
    }))
    .sort((a, b) => (b.own ?? -1) - (a.own ?? -1) || b.busy - a.busy);
}
