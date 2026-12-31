// The planner's hover tooltips, one at a time, as the game shows them: a trait's, a champion's, an
// item's, or in a line what a small control does. Whatever has one calls `tips.enter` on hover and
// `tips.leave` after; TipLayer.vue draws the open one.
// A tooltip opens after a short rest, moves at once from one anchor to the next, and stays open
// while the pointer crosses into it, so its champions can be clicked.
import { shallowRef } from 'vue';
import { clientRect } from './zoom';

export type TipTarget =
  | { kind: 'trait'; id: string }
  /** `build`: with the items it does best with (a champion on the board or in
   * the roster). */
  | { kind: 'unit'; id: string; build?: boolean }
  /** An emblem's has its trait's under it. `games`: how many the number beside it counts. */
  | { kind: 'item'; id: string; games?: number }
  /** What a control does. It opens under it. */
  | { kind: 'label'; text: string };

export interface OpenTip {
  target: TipTarget;
  /** Where its anchor was when it opened (`besideRect`). */
  rect: DOMRect;
}

/** An anchor's client rect, as wide as `beside` when a tooltip is to open clear of that. */
export function besideRect(anchor: Element, beside?: Element | null): DOMRect {
  const a = clientRect(anchor);
  const b = beside ? clientRect(beside) : a;
  return new DOMRect(b.x, a.y, b.width, a.height);
}

/** The rest before a tooltip first opens, and the grace before one closes. */
const SHOW_MS = 300;
/** A label is a glance, and covers little: it hardly waits. */
const LABEL_MS = 80;
const HIDE_MS = 160;

const open = shallowRef<OpenTip | null>(null);
let showTimer: ReturnType<typeof setTimeout> | undefined;
let hideTimer: ReturnType<typeof setTimeout> | undefined;

function clearTimers() {
  clearTimeout(showTimer);
  clearTimeout(hideTimer);
}

export const tips = {
  open,
  /**
   * The pointer came onto an anchor: open its tooltip (at once when one is already open). With
   * `grace`, an open tooltip waits out the close grace first, so the pointer can still reach it
   * across the new anchor (an item's tooltip, crossing its champion's portrait). With
   * `beside`, it opens clear of that element's sides, level with the anchor.
   */
  enter(target: TipTarget, anchor: Element | null, grace = false, beside?: Element | null) {
    if (!anchor) return;
    clearTimers();
    const show = () => (open.value = { target, rect: besideRect(anchor, beside) });
    if (open.value && grace) hideTimer = setTimeout(show, HIDE_MS);
    else if (open.value) show();
    else showTimer = setTimeout(show, target.kind === 'label' ? LABEL_MS : SHOW_MS);
  },
  /** The pointer left an anchor or the tooltip: close unless it comes back soon. */
  leave() {
    clearTimers();
    if (open.value) hideTimer = setTimeout(() => (open.value = null), HIDE_MS);
  },
  /** For `v-on`: what a control does, in a line under it. */
  label: (text: string) => ({
    pointerenter: (e: PointerEvent) =>
      tips.enter({ kind: 'label', text }, e.currentTarget as Element),
    pointerleave: () => tips.leave(),
  }),
  /** The pointer is over the tooltip itself. */
  hold() {
    clearTimeout(hideTimer);
  },
  close() {
    clearTimers();
    open.value = null;
  },
};

const GAP = 8;

/** Where a control's label goes: centred under it, and kept inside the planner. */
export function placeLabel(
  anchor: { left: number; right: number; bottom: number },
  w: number,
  room: { w: number }
): { left: number; top: number } {
  const left = (anchor.left + anchor.right - w) / 2;
  return { left: Math.max(GAP, Math.min(left, room.w - w - GAP)), top: anchor.bottom };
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
