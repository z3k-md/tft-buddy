// Where an open tooltip goes in the planner. Its size is only known once it's drawn, so it's hidden
// until then.
import { nextTick, ref, watch, type CSSProperties, type Ref } from 'vue';
import { clientRect, cssZoom } from '../../ui/zoom';
import type { OpenTip } from './tips';

const GAP = 8;

/** Where a control's label goes: centred under it, or over it at the planner's foot, and kept
 * inside. */
export function placeLabel(
  anchor: { left: number; right: number; top: number; bottom: number },
  { w, h }: { w: number; h: number },
  room: { w: number; h: number }
): { left: number; top: number } {
  const left = (anchor.left + anchor.right - w) / 2;
  return {
    left: Math.max(GAP, Math.min(left, room.w - w - GAP)),
    top: anchor.bottom + h > room.h ? anchor.top - h : anchor.bottom,
  };
}

/** Where a tooltip goes: beside its anchor, on its right unless there is no room, and kept inside
 * the planner (`room`). All in the planner's own pixels. */
export function placeTip(
  anchor: { left: number; right: number; top: number },
  tip: { w: number; h: number },
  room: { w: number; h: number }
): { left: number; top: number } {
  let left = anchor.right + GAP;
  if (left + tip.w > room.w - GAP) left = anchor.left - GAP - tip.w;
  return {
    left: Math.max(GAP, Math.min(left, room.w - tip.w - GAP)),
    top: Math.max(GAP, Math.min(anchor.top - 4, room.h - tip.h - GAP)),
  };
}

const HIDDEN: CSSProperties = { visibility: 'hidden' };

/** The style that places a tooltip's `box`. Call `place` when its size changes. */
export function usePlaced(box: Readonly<Ref<HTMLElement | null>>, open: () => OpenTip | null) {
  const style = ref(HIDDEN);

  async function place() {
    style.value = HIDDEN;
    await nextTick();
    const tip = open();
    const el = box.value;
    const planner = el?.offsetParent;
    if (!tip || !el || !planner) return;
    // The anchor is in client pixels, and the panel zooms the planner to the game's size.
    const zoom = cssZoom(planner);
    const from = clientRect(planner);
    const anchor = {
      left: (tip.rect.left - from.left) / zoom,
      right: (tip.rect.right - from.left) / zoom,
      top: (tip.rect.top - from.top) / zoom,
      bottom: (tip.rect.bottom - from.top) / zoom,
    };
    const room = { w: planner.clientWidth, h: planner.clientHeight };
    const size = { w: el.offsetWidth, h: el.offsetHeight };
    const put = tip.target.kind === 'label' ? placeLabel : placeTip;
    const { left, top } = put(anchor, size, room);
    style.value = { left: `${left}px`, top: `${top}px` };
  }
  watch(open, place);

  return { style, place };
}
