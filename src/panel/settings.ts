// The app's settings as the panel holds them. Rust keeps them, and may refuse a change.
import { shallowRef, type ShallowRef } from 'vue';
import type { Settings } from '../contract';
import { errorText } from '../errors';

/** What to change of them, and of the server's. */
export type Patch = Partial<Omit<Settings, 'server'>> & { server?: Partial<Settings['server']> };

export interface HeldSettings {
  /** As last read or saved, each time a new object; null until then. */
  readonly settings: Readonly<ShallowRef<Settings | null>>;
  /** Reads them again. Returns why it couldn't, or ''. */
  load(): Promise<string>;
  /** Saves a change. Returns why it was refused, or ''. */
  change(patch: Patch): Promise<string>;
}

export function holdSettings(
  read: () => Promise<Settings>,
  save: (settings: Settings) => Promise<Settings>
): HeldSettings {
  const settings = shallowRef<Settings | null>(null);

  // One at a time: a change begun before the last is saved would write back what that one changed.
  let last = Promise.resolve('');
  const next = (get: () => Promise<Settings>) =>
    (last = last.then(async () => {
      try {
        settings.value = await get();
        return '';
      } catch (e) {
        // A new object, so the refused control is drawn again as it was.
        settings.value &&= { ...settings.value };
        return errorText(e);
      }
    }));

  return {
    settings,
    load: () => next(read),
    change: (patch) =>
      next(async () => {
        // Onto what is saved now: Rust changes some of them itself.
        const saved = await read();
        return save({ ...saved, ...patch, server: { ...saved.server, ...patch.server } });
      }),
  };
}
