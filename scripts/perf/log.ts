// The lines of a performance log. What they hold: crates/perf/src/lib.rs, and
// src-tauri/src/dev/perf/samples.rs for the samples.

import { parseJsonl } from '../jsonl';

/** What the player can change while a log is open, and costs hang on. */
interface Conditions {
  frame?: [number, number];
  shop_fps?: number;
  read_extras?: boolean;
  shop_marks?: boolean;
  stats_window?: boolean;
}
/** What ran, and on what: the first line. What else is on it is only printed. */
export interface Session extends Conditions {
  k: 'session';
  commit?: string | null;
  cores?: number;
  span_ns?: number;
}
type Changed = { k: 'changed'; t: number } & Conditions;
export interface Window {
  k: 'window';
  t: number;
  s: number;
  round?: string;
  scene?: string;
  panel: boolean;
}
export interface Sum {
  k: 'sum';
  t: number;
  span: string;
  tag?: string;
  in?: string;
  n: number;
  wall_ms: number;
  self_ms: number;
  /** Missing when only the clock was read. */
  cpu_ms?: number;
  self_cpu_ms?: number;
  max_ms: number;
  /** Its histogram: slot, count, slot, count… */
  h?: number[];
}
export interface Slow {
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
export interface Count {
  k: 'count';
  t: number;
  name: string;
  tag?: string;
  n: number;
}
export interface Cpu {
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
export type Line = Session | Changed | Window | Sum | Slow | Count | Cpu | Epoch;

export const parse = parseJsonl<Line>;

export const named = (name: string, tag?: string) => (tag ? `${name}:${tag}` : name);
export const sceneOf = (w: Window) => w.scene ?? 'unknown';
export const panelOf = (w: Window) => (w.panel ? 'open' : 'closed');
