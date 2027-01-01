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
// those with the panel open or closed; `--against`, without `--by`, puts another's numbers beside these.
// `--json` prints it all for other tools: the report, or with `--by` a list of them.
//
// CPU is in percent of one core: 100 is a core kept busy. Only the whole machine's is of all its
// cores, and says how far two logs can be compared: a busy machine makes every step dearer. The
// GPU's is of one of its engines; what Windows spends putting the app's windows over the game isn't
// in the app's. A step's own cost leaves out the steps inside it, so the own costs add up without
// counting anything twice. Percentiles are of every call, to within 7%. Logs from before 2026-12-30
// have none.

import { closeSync, existsSync, openSync, readdirSync, readFileSync, readSync } from 'node:fs';
import { basename, join } from 'node:path';
import { parseArgs } from 'node:util';

import { DATA_DIR } from './data-dir';
import { parse, sceneOf, type Line } from './perf/log';
import { reads, render, trend, type Group } from './perf/print';
import { report } from './perf/report';
import { Tally, tallyMatches, type Only } from './perf/tally';

const DIR = join(DATA_DIR, 'perf');
const BY = ['match', 'commit', 'log', 'scene', 'panel'] as const;
const PANEL = ['closed', 'open'] as const;

const OPTIONS = {
  all: { type: 'boolean' },
  json: { type: 'boolean' },
  by: { type: 'string' },
  scene: { type: 'string' },
  panel: { type: 'string' },
  against: { type: 'string' },
  top: { type: 'string', default: '40' },
} as const;

type By = (typeof BY)[number];
/** A match's windows, or those of one scene or one way of the panel, and what each `--by` calls it. */
type Part = Record<By, string> & { tally: Tally };

function fail(why: string): never {
  console.error(why);
  process.exit(1);
}

function commitOf(lines: Line[]): string {
  return lines.find((l) => l.k === 'session')?.commit ?? 'unknown';
}

/** The commit a log is of, from its first line: the rest is megabytes. */
function builtFrom(path: string): string {
  const file = openSync(path, 'r');
  const start = Buffer.alloc(4096);
  const n = readSync(file, start);
  closeSync(file);
  return commitOf(parse(start.toString('utf8', 0, n).split('\n', 1)[0]));
}

/** The logs kept, oldest first. */
function logs(): string[] {
  if (!existsSync(DIR)) return [];
  const names = readdirSync(DIR).filter((name) => name.endsWith('.jsonl'));
  return names.sort().map((name) => join(DIR, name));
}

/** The logs an argument stands for. */
function find(what: string): string[] {
  if (existsSync(what)) return [what];
  const built = logs().filter((path) => builtFrom(path).startsWith(what));
  return built.length ? built : fail(`No log at ${what}, nor of a commit called that.`);
}

function partsOf(path: string, only: Only, by?: By): Part[] {
  const lines = parse(readFileSync(path, 'utf8'));
  const log = basename(path, '.jsonl');
  const windows = lines.filter((l) => l.k === 'window');
  const scenes = by === 'scene' && !only.scene ? new Set(windows.map(sceneOf)) : [only.scene];
  const panels = by === 'panel' && !only.panel ? PANEL : [only.panel];
  return [...scenes].flatMap((scene) =>
    panels.flatMap((panel) =>
      [...tallyMatches(lines, { scene, panel })].map(([match, tally]) => ({
        log,
        commit: commitOf(lines),
        match: `${log} #${match}`,
        scene: scene ?? '',
        panel: panel ?? '',
        tally,
      }))
    )
  );
}

/** A lobby isn't a match, nor is what came before the reader's first look. */
const played = (t: Tally) =>
  [...t.scenes.values()].some(({ scene }) => scene !== 'off' && scene !== 'unknown');

const total = (parts: Part[]) => report(Tally.of(parts.map((part) => part.tally)));

function groupBy(by: By, parts: Part[]): Group[] {
  const counted = by === 'match' ? parts.filter((part) => played(part.tally)) : parts;
  const names = new Set(counted.map((part) => part[by]));
  return [...names].map((name) => ({
    name,
    report: total(counted.filter((part) => part[by] === name)),
  }));
}

function optionsOf(args: string[]) {
  try {
    return parseArgs({ args, options: OPTIONS, allowPositionals: true });
  } catch (e) {
    return fail(e instanceof Error ? e.message : String(e));
  }
}

function oneOf<T extends string>(name: string, value: string | undefined, takes: readonly T[]) {
  const known = takes.find((v) => v === value);
  if (value !== undefined && !known) fail(`--${name} takes ${takes.join(', ')}`);
  return known;
}

function main(args: string[]) {
  const { values, positionals: named } = optionsOf(args);
  const { all, json, scene, against } = values;
  const top = Number(values.top);
  if (!(top > 0)) fail('--top takes a number of steps');
  const by = oneOf('by', values.by, BY);
  const panel = oneOf('panel', values.panel, PANEL);
  if (by && against) fail("--by has nowhere to put --against's numbers: give one or the other.");

  const paths = all ? logs() : named.length ? [...new Set(named.flatMap(find))] : logs().slice(-1);
  if (!paths.length)
    fail(`No log in ${DIR}: turn on Enable performance logging in Settings and play a game.`);
  // One log in memory at a time.
  const read = (paths: string[]) => paths.flatMap((path) => partsOf(path, { scene, panel }, by));
  const parts = read(paths);
  if (!parts.some((part) => part.tally.s)) fail(`${paths.join(', ')}: no such windows.`);

  if (by) {
    const groups = groupBy(by, parts);
    if (json) console.log(JSON.stringify(groups.map((g) => ({ [by]: g.name, ...g.report }))));
    else console.log(`${trend(by, groups)}\n\nReads of looks a second\n${reads(by, groups)}`);
    return;
  }
  const now = total(parts);
  const was = against ? total(read(find(against))) : undefined;
  if (json) {
    console.log(JSON.stringify(was ? { now, was } : now));
    return;
  }
  console.log(
    paths.length > 3 ? `${paths.length} logs, ${paths[0]} to ${paths.at(-1)}` : paths.join('\n')
  );
  console.log(render(now, top, was));
}

if (import.meta.main) main(process.argv.slice(2));
