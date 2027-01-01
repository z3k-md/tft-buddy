// A champion in a list, dragged onto the board (rosterDrag.ts) or clicked: a press that moves past
// the threshold is a drag, and the click its release makes isn't one.
import { onBeforeUnmount, onDeactivated } from 'vue';
import { rosterDrag, type Pointer } from './rosterDrag';
import type { Hex } from '../../contract';
import { cssZoom } from '../../ui/zoom';

export function useUnitDrag(
  unitId: () => string,
  /** The board can take another of it. */
  fits: () => boolean,
  drop: (hex: Hex) => void
) {
  let justDragged = false;
  /** The press made here last. */
  let pressed: Pointer | null = null;
  // No release reaches an element that's gone: a match of the search on Esc, a tab on ←.
  function letGo() {
    if (rosterDrag.state.value?.by === pressed) rosterDrag.cancel();
  }
  onBeforeUnmount(letGo);
  onDeactivated(letGo);

  return {
    /** For `v-on`. */
    presses: {
      pointerdown(e: PointerEvent) {
        if (e.button !== 0 || !fits()) return;
        const el = e.currentTarget as HTMLElement;
        el.setPointerCapture(e.pointerId);
        rosterDrag.begin(unitId(), e, cssZoom(el));
        pressed = e;
      },
      pointermove: rosterDrag.move,
      pointerup(e: PointerEvent) {
        const { dragged, hex } = rosterDrag.finish(e);
        if (!dragged) return;
        justDragged = true;
        // The click comes right after, if at all: a later one is the player's.
        setTimeout(() => (justDragged = false), 0);
        if (hex) drop(hex);
      },
      pointercancel: rosterDrag.cancel,
    },
    /** Whether a click is one, and not the end of a drag. */
    clicked: () => !justDragged,
  };
}
