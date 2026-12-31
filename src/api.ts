// The app's own commands: status and settings. The planner's live in planner/bridge.ts.
import { invoke } from './perf';
import type { UnlistenFn } from '@tauri-apps/api/event';
import type { Settings, Status } from './contract';
import { listen } from './ipc';
import { createMarksSwitch } from './marks';

/** In a plain browser (`bun run vite`) there is no backend. */
export const HAS_BACKEND = '__TAURI_INTERNALS__' in window;

/** Calls back with the status now and then once a second, and keeps the marks switch to it. */
export async function watchStatus(onStatus: (status: Status) => void): Promise<UnlistenFn> {
  const take = (status: Status) => {
    shopMarks.fromStatus(status.shop_marks);
    onStatus(status);
  };
  const unlisten = await listen('status', take);
  invoke('get_status')
    .then(take)
    .catch(() => undefined);
  return unlisten;
}

export const getSettings = () => invoke('get_settings');

/** Turns the shop marks on or off and saves it; resolves to the setting as saved. */
const setShopMarks = (on: boolean) => invoke('set_shop_marks', { on });
/** The shop marks switch this window shows, in every place it shows it. */
export const shopMarks = createMarksSwitch(setShopMarks);
/** Flips it; a refusal has flipped it back by itself. */
export const toggleMarks = () => void shopMarks.set(!shopMarks.on.value).catch(() => undefined);
export const setSettings = (settings: Settings) => invoke('set_settings', { settings });
export const quit = () => invoke('quit');
/** Checks for an update now and downloads it: the version that is ready, or null. */
export const checkForUpdate = () => invoke('update_check');
/** Installs the downloaded update now, in a game too. The app restarts. */
export const installUpdate = () => invoke('update_install');
/** Settings is recording a chord: Rust releases the planner chord meanwhile. */
export const setChordRecording = (on: boolean) => invoke('planner_chord_recording', { on });
