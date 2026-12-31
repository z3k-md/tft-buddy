// The app's own commands: status and settings. The planner's live in planner/contract/bridge.ts.
import { invoke } from './perf';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { createMarksSwitch } from './marks';

export interface Status {
  /** The game window, while it's open. */
  game: object | null;
  capturing: boolean;
  read_fps: number;
  read_ms: number | null;
  /** Something that keeps the shop marks from working, in one line. */
  notice: string | null;
  last_error: { message: string; t_ms: number } | null;
  /** The planner chord as set ("Ctrl+H"); empty when it’s off. */
  hotkey: string;
  /** The chord for the player's own board, likewise ("Ctrl+S"). */
  board_hotkey: string;
  /** The shop marks are on (Settings.shop_marks); the button's right-click flips it. */
  shop_marks: boolean;
  /** This build has the game-state reader's stats window. */
  stats_window_available: boolean;
  /** Why the planner chord doesn’t work (another app holds it), while that lasts. */
  hotkey_problem: string | null;
  /** The same of the board's. */
  board_hotkey_problem: string | null;
  /** The version running. */
  version: string;
  /** The newer version that installs once the player isn't in a game. */
  update: string | null;
}

/** The lowest rank whose games the stats count, whether that is the player's own or their lobby's
 * average, and the regions they're from (crates/link/src/sample.rs). */
export type Rank = 'emerald' | 'diamond' | 'master' | 'grandmaster' | 'challenger';
export type RankedBy = 'player' | 'lobby';
export type Region = 'na' | 'euw' | 'kr';
export interface Sample {
  by: RankedBy;
  rank: Rank;
  /** At least one. */
  regions: Region[];
}

export interface Settings {
  shop_marks: boolean;
  shop_fps: number;
  show_stats_window: boolean;
  plan_strip: boolean;
  collab_badge: boolean;
  read_extras: boolean;
  log_performance: boolean;
  button_pos: { x: number; y: number } | null;
  panel_pos: { x: number; y: number } | null;
  /** The stats window's top-right corner, once dragged. */
  stats_pos: { x: number; y: number } | null;
  stats_collapsed: boolean;
  /** The plan strip, once dragged, as shares of the room it has to move in. */
  strip_pos: { x: number; y: number } | null;
  /** The plan strip's size, set by its grip. */
  strip_scale: number;
  /** The Collab badge, once dragged. */
  collab_pos: { x: number; y: number } | null;
  hotkey: string;
  board_hotkey: string;
  server: { server_url: string; sample: Sample };
  /** Start with Windows; null until an installed build has turned it on. */
  start_with_windows: boolean | null;
  /** The welcome has been read. */
  welcomed: boolean;
}

/** In a plain browser (`bun run vite`) there is no backend. */
export const HAS_BACKEND = '__TAURI_INTERNALS__' in window;

const getStatus = () => invoke<Status>('get_status');

/** Calls back with the status now and then once a second, and keeps the marks switch to it. */
export async function watchStatus(onStatus: (status: Status) => void): Promise<UnlistenFn> {
  const take = (status: Status) => {
    shopMarks.fromStatus(status.shop_marks);
    onStatus(status);
  };
  const unlisten = await listen<Status>('status', (event) => take(event.payload));
  getStatus()
    .then(take)
    .catch(() => undefined);
  return unlisten;
}

export const getSettings = () => invoke<Settings>('get_settings');

/** Turns the shop marks on or off and saves it; resolves to the setting as saved. */
const setShopMarks = (on: boolean) => invoke<boolean>('set_shop_marks', { on });
/** The shop marks switch this window shows, in every place it shows it. */
export const shopMarks = createMarksSwitch(setShopMarks);
/** Flips it; a refusal has flipped it back by itself. */
export const toggleMarks = () => void shopMarks.set(!shopMarks.on.value).catch(() => undefined);
export const setSettings = (settings: Settings) => invoke<Settings>('set_settings', { settings });
export const quit = () => invoke<void>('quit');
/** Checks for an update now and downloads it: the version that is ready, or null. */
export const checkForUpdate = () => invoke<string | null>('update_check');
/** Installs the downloaded update now, in a game too. The app restarts. */
export const installUpdate = () => invoke<void>('update_install');
/** Settings is recording a chord: Rust releases the planner chord meanwhile. */
export const setChordRecording = (on: boolean) => invoke<void>('planner_chord_recording', { on });
