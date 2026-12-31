// What closes something that's open over the page: a press anywhere outside it, or Esc.
import { onBeforeUnmount, watch } from 'vue';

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
  function listen(on: boolean) {
    const change = on ? 'addEventListener' : 'removeEventListener';
    window[change]('pointerdown', away as EventListener, true);
    window[change]('keydown', escape as EventListener, true);
  }
  watch(open, listen, { immediate: true });
  onBeforeUnmount(() => listen(false));
}
