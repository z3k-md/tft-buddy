// The marks to draw: the last sent, until the clock passes `expires_ms`, so a stalled feed shows
// nothing rather than old frames over new cards.
import { shallowRef, watch, type ShallowRef } from 'vue';
import type { SentMarks, ShopMark } from '../contract';

/** Call in setup. */
export function useUnexpired(sent: () => SentMarks | null): Readonly<ShallowRef<ShopMark[]>> {
  const shown = shallowRef<ShopMark[]>([]);
  watch(
    sent,
    (now, _, onCleanup) => {
      const left = now ? now.expires_ms - Date.now() : -1;
      shown.value = now && left >= 0 ? now.marks : [];
      if (left < 0) return;
      const timer = setTimeout(() => (shown.value = []), left + 1);
      onCleanup(() => clearTimeout(timer));
    },
    { immediate: true }
  );
  return shown;
}
