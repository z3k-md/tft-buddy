// The app's status, as each window hears it, and the shop marks switch kept to it.
import type { UnlistenFn } from '@tauri-apps/api/event';
import type { Status } from './contract';
import { invoke, listen } from './ipc';
import { createMarksSwitch } from './marks';

/** The shop marks switch this window shows, in every place it shows it. */
export const shopMarks = createMarksSwitch((on) => invoke('set_shop_marks', { on }));
/** Flips it; a refusal has flipped it back by itself. */
export const toggleMarks = () => void shopMarks.set(!shopMarks.on.value).catch(() => undefined);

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
