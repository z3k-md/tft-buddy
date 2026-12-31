// What closes something that's open over the page: a press anywhere outside it, or Esc.
import { watch } from 'vue';

/** While `open`, calls `close` for either. `within` is it, and what it's opened by. */
export function useAway(
  within: () => readonly (Element | null)[],
  open: () => boolean,
  close: (by: 'press' | 'escape') => void
) {
  function away(e: PointerEvent) {
    if (!within().some((el) => el?.contains(e.target as Node))) close('press');
  }
  function escape(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopImmediatePropagation();
    close('escape');
  }
  watch(
    open,
    (on, _, onCleanup) => {
      if (!on) return;
      const listening = new AbortController();
      const options = { capture: true, signal: listening.signal };
      window.addEventListener('pointerdown', away, options);
      window.addEventListener('keydown', escape, options);
      onCleanup(() => listening.abort());
    },
    { immediate: true }
  );
}
