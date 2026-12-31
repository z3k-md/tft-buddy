// A champion in a list, dragged onto the board (rosterDrag.ts) or clicked: a press that moves past
// the threshold is a drag, and the click its release makes isn't one.
import { rosterDrag } from './rosterDrag';
import type { Hex } from '../contract/types';
import { cssZoom } from '../../ui/zoom';

export function useUnitDrag(
  unitId: () => string,
  /** The board can take another of it. */
  fits: () => boolean,
  drop: (hex: Hex) => void
) {
  let justDragged = false;
  return {
    /** For `v-on`. */
    presses: {
      pointerdown(e: PointerEvent) {
        if (e.button !== 0 || !fits()) return;
        const el = e.currentTarget as HTMLElement;
        el.setPointerCapture(e.pointerId);
        rosterDrag.begin(unitId(), e, cssZoom(el));
      },
      pointermove: rosterDrag.move,
      pointerup(e: PointerEvent) {
        const { dragged, drop: dropped } = rosterDrag.finish(e);
        if (!dragged) return;
        justDragged = true;
        // The click comes right after, if at all: a later one is the player's.
        setTimeout(() => (justDragged = false), 0);
        if (dropped) drop(dropped.hex);
      },
      pointercancel: rosterDrag.cancel,
    },
    /** Whether a click is one, and not the end of a drag. */
    clicked: () => !justDragged,
  };
}
