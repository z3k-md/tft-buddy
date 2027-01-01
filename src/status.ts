// The app's status, as each window hears it, and the shop marks switch kept to it.
import type { UnlistenFn } from '@tauri-apps/api/event';
import type { Status } from './contract';
import { invoke, listen } from './ipc';
import { createMarksSwitch } from './marks';
import { latest } from './ui/latest';

/** The shop marks switch this window shows, in every place it shows it. */
export const shopMarks = createMarksSwitch((on) => invoke('set_shop_marks', { on }));
/** Flips it; a refusal has flipped it back by itself. */
export const toggleMarks = () => void shopMarks.set(!shopMarks.on.value).catch(() => undefined);

/** Calls back with the status now and then once a second, and keeps the marks switch to it. */
export async function watchStatus(onStatus: (status: Status) => void): Promise<UnlistenFn> {
  const status = latest(
    () => invoke('get_status'),
    (now) => {
      shopMarks.fromStatus(now.shop_marks);
      onStatus(now);
    }
  );
  const unlisten = await listen('status', status.accept);
  void status.load();
  return unlisten;
}
