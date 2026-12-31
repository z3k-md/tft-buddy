import { named } from './log';
import type { Main, Region, Report, Spread, Step } from './report';

/** What each main number is called, and how many digits it's worth. */
const MAIN: Record<keyof Main, [title: string, digits: number]> = {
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

/** The main numbers that `--by` has a column for. */
const COLUMNS: [name: keyof Main, head: string][] = [
  ['game_fps', 'game fps'],
  ['shop_fps', 'shop/s'],
  ['shop_on_time_pct', 'on time %'],
  ['outline_sent_p95_ms', 'sent p95'],
  ['outline_painted_p95_ms', 'painted p95'],
  ['change_to_outline_p95_ms', 'change p95'],
  ['roll_to_names_p95_ms', 'roll p95'],
  ['board_age_p95_ms', 'board age p95'],
  ['shop_read_cpu_ms', 'shop CPU ms'],
  ['board_read_cpu_ms', 'board CPU ms'],
  ['core_pct', 'core %'],
  ['others_pct', 'rest of PC %'],
  ['gpu_pct', 'GPU %'],
];

const f = (v: number | null | undefined, digits = 2) => (v == null ? '-' : v.toFixed(digits));

type Column<T> = [head: string, cell: (row: T) => string];

/** Columns lined up, the first on the left and the rest on the right; one not given is left out. */
function table<T>(rows: T[], given: (Column<T> | undefined)[]): string {
  const columns = given.filter((column) => column !== undefined);
  const cells = [columns.map(([head]) => head)];
  for (const row of rows) cells.push(columns.map(([, cell]) => cell(row)));
  const widths = columns.map((_, i) => Math.max(...cells.map((line) => line[i].length)));
  return cells
    .map((line) => line.map((c, i) => (i ? c.padStart(widths[i]) : c.padEnd(widths[i]))).join('  '))
    .map((line) => `  ${line.trimEnd()}`)
    .join('\n');
}

/** A titled table; nothing when it has no rows. */
function section<T>(title: string, rows: T[], columns: (Column<T> | undefined)[]): string[] {
  return rows.length ? [`\n${title}\n${table(rows, columns)}`] : [];
}

/** The whole report, with the numbers of `was` beside its own. Of the steps, the `top` dearest. */
export function render(r: Report, top: number, was?: Report): string {
  return [
    about(r),
    `${f(r.s / 60, 1)} min; ${f(r.core, 1)}% of one core on average` +
      (was ? ` (was ${f(was.core, 1)}%)` : ''),
    ...mainNumbers(r, was),
    ...regions(r.regions),
    ...scenes(r, was),
    ...section('The GPU, % of the time each kind of engine was busy', r.gpu, [
      ['engine', (g) => g.engine],
      ['the app', (g) => f(g.app)],
      ['its windows', (g) => f(g.webview)],
      ['everything', (g) => f(g.machine)],
    ]),
    ...processes(r),
    ...steps(r, top, was),
    ...section('Counts', r.counts, [
      ['what', (c) => c.name],
      ['n', (c) => String(c.n)],
      ['per s', (c) => f(c.perS, 1)],
    ]),
    ...section('Slowest calls', r.slow, [
      ['step', (s) => named(s.span, s.tag)],
      ['in', (s) => s.in ?? ''],
      ['at s', (s) => f(s.t, 1)],
      ['ms', (s) => f(s.wall_ms, 1)],
      ['CPU ms', (s) => f(s.cpu_ms, 1)],
      ['pixels', (s) => s.px?.join('x') ?? ''],
      ['thread', (s) => s.thread],
    ]),
  ].join('\n');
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
      const some = [...all].slice(0, 5).join(', ');
      const more = all.size > 5 ? ` and ${all.size - 5} more` : '';
      return `${name} ${some}${more}${r.changed.includes(name) ? ' (changed since)' : ''}`;
    })
    .join(' · ');
}

function mainNumbers(r: Report, was?: Report): string[] {
  const names = (Object.keys(MAIN) as (keyof Main)[]).filter(
    (name) => r.main[name] !== null || (was && was.main[name] !== null)
  );
  return section('The main numbers', names, [
    ['', (name) => MAIN[name][0]],
    ['now', (name) => f(r.main[name], MAIN[name][1])],
    was && ['was', (name) => f(was.main[name], MAIN[name][1])],
  ]);
}

function regions(all: Region[]): string[] {
  const pair = (head: string, of: (p: Region) => Spread): Column<Region>[] => [
    [head, (p) => f(of(p)[0], 0)],
    ['p95', (p) => f(of(p)[1], 0)],
  ];
  const inAll = (p: Region) => Object.values(p.split).reduce<number>((a, ms) => a + (ms ?? 0), 0);
  return [
    ...section(
      'Parts of the screen, ms at p50 and p95: capture → state, change → features, and age as features get it',
      all,
      [
        ['part', (p) => p.name],
        ['read/s', (p) => f(p.read, 1)],
        ['same/s', (p) => f(p.same, 1)],
        ['late/s', (p) => f(p.overtaken, 1)],
        ['in vain %', (p) => f(p.forNothing, 0)],
        ...pair('state', (p) => p.toState),
        ...pair('told', (p) => p.toFeatures),
        ...pair('age', (p) => p.age),
      ]
    ),
    ...section(
      'Where the time from a change to the features goes, ms on average; and readings doubted at first',
      all.filter((p) => p.split.read !== null),
      [
        ['part', (p) => p.name],
        ['next look', (p) => f(p.split.look, 0)],
        ['copy, cut', (p) => f(p.split.cut, 0)],
        ['in lane', (p) => f(p.split.lane, 0)],
        ['read', (p) => f(p.split.read, 0)],
        ['tick', (p) => f(p.split.tick, 0)],
        ['in all', (p) => f(inAll(p), 0)],
        ['doubted', (p) => String(p.doubted)],
        ['borne out', (p) => String(p.seconded)],
        ['after ms', (p) => f(p.secondedMs, 0)],
      ]
    ),
  ];
}

function scenes(r: Report, was?: Report): string[] {
  type Scene = Report['scenes'][number];
  const called = (s: Scene) => (s.panel ? `${s.scene}, panel open` : s.scene);
  const before = new Map(was?.scenes.map((s) => [called(s), s.core]));
  return section('By scene', r.scenes, [
    ['scene', called],
    ['min', (s) => f(s.s / 60, 1)],
    ['core %', (s) => f(s.core, 1)],
    was && ['was %', (s) => f(before.get(called(s)), 1)],
  ]);
}

function processes(r: Report): string[] {
  const memory = new Map(r.memory);
  return [
    ...section('Processes', r.processes, [
      ['process', ([name]) => name],
      ['core %', ([, pct]) => f(pct)],
      ['MB', ([name]) => f(memory.get(name) ?? 0, 0)],
    ]),
    ...section(
      "The app's threads",
      r.threads.filter(([, pct]) => pct >= 0.01),
      [
        ['thread', ([name]) => name],
        ['core %', ([, pct]) => f(pct)],
      ]
    ),
  ];
}

function steps(r: Report, top: number, was?: Report): string[] {
  const key = (s: Step) => `${s.in}>${s.name}`;
  const before = new Map(was?.steps.map((s) => [key(s), s.own]));
  const costs = r.steps.filter((s) => s.own !== null);
  const waits = r.steps.filter((s) => s.own === null && !s.name.startsWith('state.'));
  const explained = costs.reduce((a, s) => a + (s.own ?? 0), 0);
  return [
    ...section(
      `Steps by their own CPU (${f(explained, 1)}% of a core in all; OCR's engine runs on unnamed threads)`,
      costs.slice(0, top),
      [
        ['step', (s) => s.name],
        ['in', (s) => s.in],
        ['calls/s', (s) => f(s.perS, 1)],
        ['own %', (s) => f(s.own)],
        was && ['was %', (s) => f(before.get(key(s)))],
        ['all %', (s) => f(s.all)],
        ['CPU ms', (s) => f(s.each, 3)],
        ['p50 ms', (s) => f(s.p50)],
        ['p95 ms', (s) => f(s.p95)],
        ['max ms', (s) => f(s.max, 1)],
      ]
    ),
    ...section('Waits, and what the windows timed (clock time only)', waits.slice(0, top), [
      ['step', (s) => s.name],
      ['calls/s', (s) => f(s.perS, 1)],
      ['busy %', (s) => f(s.busy)],
      ['p50 ms', (s) => f(s.p50)],
      ['p95 ms', (s) => f(s.p95)],
      ['max ms', (s) => f(s.max, 1)],
    ]),
  ];
}

/** A match, a commit, or whatever else `--by` tells apart. */
export interface Group {
  name: string;
  report: Report;
}

/** The main numbers of each group. */
export function trend(by: string, groups: Group[]): string {
  return table(groups, [
    [by, (g) => g.name],
    ['min', (g) => f(g.report.s / 60, 0)],
    ...COLUMNS.map(([name, head]): Column<Group> => [
      head,
      (g) => f(g.report.main[name], MAIN[name][1]),
    ]),
  ]);
}

/** How often each part of the screen is read, of how often it's looked at, a second. */
export function reads(by: string, groups: Group[]): string {
  const parts = new Set(groups.flatMap((g) => g.report.regions.map((p) => p.name)));
  return table(groups, [
    [by, (g) => g.name],
    ...[...parts].map((part): Column<Group> => [
      part,
      (g) => {
        const p = g.report.regions.find((p) => p.name === part);
        return p ? `${f(p.read, 1)}/${f(p.read + p.same, 1)}` : '-';
      },
    ]),
  ]);
}
