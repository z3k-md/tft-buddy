// Checking for an update from Settings, and installing one that is ready.
import { ref, watch } from 'vue';
import { errorText } from '../errors';

export interface UpdateCommands {
  /** Checks now and downloads what there is: its version, or null. */
  check: () => Promise<string | null>;
  /** Installs what is downloaded now, in a game too. The app restarts. */
  install: () => Promise<unknown>;
}

/** Call in setup. `ready` is the version that is downloaded, if any, as the status says. */
export function useUpdate(ready: () => string | null, { check, install }: UpdateCommands) {
  const busy = ref<'checking' | 'installing' | null>(null);
  /** How the last press went, when there's nothing else to show for it. */
  const outcome = ref('');
  watch(ready, (version) => version && (outcome.value = ''));

  async function press(what: 'checking' | 'installing') {
    busy.value = what;
    outcome.value = '';
    try {
      if (what === 'installing') await install();
      else if (!(await check())) outcome.value = 'Up to date';
      // The status names it within a second.
      else if (!ready()) await new Promise((named) => watch(ready, named, { once: true }));
    } catch (e) {
      outcome.value = errorText(e);
    }
    busy.value = null;
  }
  return { busy, outcome, press };
}
