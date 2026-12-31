// The app's settings as the panel holds them. Rust keeps them, and may refuse a change.
import { shallowRef, type ShallowRef } from 'vue';
import type { Settings } from '../contract';
import { errorText } from '../errors';

/** What to change of them, and of the server's. */
export type Patch = Partial<Omit<Settings, 'server'>> & { server?: Partial<Settings['server']> };

export interface HeldSettings {
  /** As last read or saved, each time a new object; null until then. */
  readonly settings: Readonly<ShallowRef<Settings | null>>;
  load(): Promise<void>;
  /** Saves a change. Returns why it was refused, or ''. */
  change(patch: Patch): Promise<string>;
}

export function holdSettings(
  read: () => Promise<Settings>,
  save: (settings: Settings) => Promise<Settings>
): HeldSettings {
  const settings = shallowRef<Settings | null>(null);
  return {
    settings,
    async load() {
      settings.value = await read();
    },
    async change(patch) {
      try {
        // Onto what is saved now: Rust changes some of them itself.
        const saved = await read();
        const server = { ...saved.server, ...patch.server };
        settings.value = await save({ ...saved, ...patch, server });
        return '';
      } catch (e) {
        // A new object, so the refused control is drawn again as it was.
        settings.value &&= { ...settings.value };
        return errorText(e, JSON.stringify);
      }
    },
  };
}
