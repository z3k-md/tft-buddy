// The runtime validators for Settings and Status in api.ts, used by api.test.ts to check the
// fixtures Rust is held to (src-tauri/tests/fixtures/settings.json, statuses.json). Settings loads
// with `#[serde(default)]`, so a field renamed on one side alone would silently reset to its default
// on the next save; this pins both sides to one shape. Like planner/types.check.ts, it is part of
// the app's typecheck, so the compiler holds the validators and the types to each other.

import type { Settings, Status } from './api';
import {
  array,
  bool,
  nullable,
  num,
  object,
  oneOf,
  same,
  some,
  str,
  uint,
  type Out,
} from './check';

export const rank = oneOf('emerald', 'diamond', 'master', 'grandmaster', 'challenger');
export const rankedBy = oneOf('player', 'lobby');
const region = oneOf('na', 'euw', 'kr');

export const settings = object({
  shop_marks: bool,
  shop_fps: num,
  show_stats_window: bool,
  plan_strip: bool,
  collab_badge: bool,
  read_extras: bool,
  log_performance: bool,
  button_pos: nullable(object({ x: num, y: num })),
  panel_pos: nullable(object({ x: num, y: num })),
  stats_pos: nullable(object({ x: num, y: num })),
  stats_collapsed: bool,
  strip_pos: nullable(object({ x: num, y: num })),
  strip_scale: num,
  collab_pos: nullable(object({ x: num, y: num })),
  hotkey: str,
  board_hotkey: str,
  server: object({
    server_url: str,
    sample: object({ by: rankedBy, rank, regions: array(region) }),
  }),
  start_with_windows: nullable(bool),
  welcomed: bool,
});

export const status = object({
  game: nullable(some),
  capturing: bool,
  read_fps: num,
  read_ms: nullable(num),
  notice: nullable(str),
  last_error: nullable(object({ message: str, t_ms: uint })),
  hotkey: str,
  board_hotkey: str,
  shop_marks: bool,
  stats_window_available: bool,
  hotkey_problem: nullable(str),
  board_hotkey_problem: nullable(str),
  version: str,
  update: nullable(str),
});

export const typesMatch = [
  same<Out<typeof settings>, Settings>(true),
  same<Out<typeof status>, Status>(true),
];
