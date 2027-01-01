// One of Explorer's cards dragged to another place in the chain. A press that doesn't drag is a
// click on what it started on.
import { computed, shallowRef, watch, type Ref } from 'vue';
import { clientRect, cssZoom } from '../../ui/zoom';
import { DRAG_THRESHOLD } from '../drag/rosterDrag';
import type { Card } from './cards';

interface Drag {
  from: number;
  /** Its place among the others. */
  to: number;
  startY: number;
  /** How far it is from where it was, in the page's own pixels. */
  by: number;
  zoom: number;
  moved: boolean;
}

export function useCardDrag(
  cards: Readonly<Ref<readonly Card[]>>,
  /** The cards' elements, in order. */
  elements: () => HTMLElement[],
  carry: (from: number, to: number) => void
) {
  const drag = shallowRef<Drag | null>(null);
  /** The card that's off its place; null until a press is a drag. */
  const carried = computed(() => (drag.value?.moved ? drag.value : null));
  /** The press that's ending was a drag, not a click on what it started on. */
  let dragged = false;

  function press(e: PointerEvent, from: number) {
    if (e.button !== 0) return;
    const zoom = cssZoom(e.currentTarget as HTMLElement);
    drag.value = { from, to: from, startY: e.clientY, by: 0, zoom, moved: false };
  }
  function move(e: PointerEvent) {
    const d = drag.value;
    if (!d) return;
    // Let go of outside the card, before it was a drag.
    if (!e.buttons) return cancel();
    const off = e.clientY - d.startY;
    if (!d.moved) {
      if (Math.abs(off) < DRAG_THRESHOLD) return;
      // Not sooner, or the card would be clicked and not the button on it.
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
      dragged = true;
    }
    const others = elements().filter((_, at) => at !== d.from);
    const to = others.filter((el) => {
      const r = clientRect(el);
      return r.y + r.height / 2 < e.clientY;
    }).length;
    drag.value = { ...d, to, by: off / d.zoom, moved: true };
  }
  function release() {
    const d = carried.value;
    drag.value = null;
    // The click comes right after, if at all: a later one is the player's.
    setTimeout(() => (dragged = false));
    if (d && d.to !== d.from) carry(d.from, d.to);
  }
  function cancel() {
    drag.value = null;
    dragged = false;
  }
  // Backspace mid-drag, say: its place may be another card's now, or none's.
  watch(cards, () => drag.value && cancel());

  return {
    carried,
    /** The card it would come before; their number for after them all. */
    before: computed(() => {
      const d = carried.value;
      if (!d || d.to === d.from) return null;
      return d.to < d.from ? d.to : d.to + 1;
    }),
    /** Whether a click is one, and not the end of a drag. */
    clicked: () => !dragged,
    /** For `v-on`. */
    presses: (at: number) => ({
      pointerdown: (e: PointerEvent) => press(e, at),
      pointermove: move,
      pointerup: release,
      pointercancel: cancel,
    }),
  };
}
