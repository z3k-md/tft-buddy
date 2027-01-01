// The planner's hover tooltips, one at a time, as the game shows them: a trait's, a champion's, an
// item's, or in a line what a small control does. Whatever has one takes its listeners from
// `tips.on` or `tips.label`; TipLayer.vue draws the open one.
// A tooltip opens after a short rest, moves at once from one anchor to the next, and stays open
// while the pointer crosses into it, so its champions can be clicked. Anchors nest: the innermost
// under the pointer has its say.
import { shallowRef } from 'vue';
import { clientRect } from '../../ui/zoom';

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

/** The rest before a tooltip first opens. */
const SHOW_MS = 300;
/** A label is a glance, and covers little: it hardly waits. */
const LABEL_MS = 80;
/** The grace before one closes. */
const HIDE_MS = 160;

interface Anchor {
  el: Element;
  target: TipTarget;
  /** Its tooltip opens clear of this one's sides, level with the anchor. */
  beside?: Element | null;
}

const open = shallowRef<OpenTip | null>(null);
/** The anchors the pointer is on, each in the one before. */
let over: Anchor[] = [];
let timer: ReturnType<typeof setTimeout> | undefined;

/** Opens the innermost anchor's that's still on the page, or closes. */
function show() {
  clearTimeout(timer);
  over = over.filter((a) => a.el.isConnected);
  const on = over.at(-1);
  open.value = on ? { target: on.target, rect: besideRect(on.el, on.beside) } : null;
}
function showIn(ms: number) {
  clearTimeout(timer);
  timer = setTimeout(show, ms);
}
function rest() {
  const on = over.at(-1);
  if (on) showIn(on.target.kind === 'label' ? LABEL_MS : SHOW_MS);
}

export const tips = {
  open,
  /** For `v-on`: what opens over an element, or null for nothing just now. */
  on: (target: (el: Element) => TipTarget | null, beside?: () => Element | null) => ({
    pointerenter(e: PointerEvent) {
      const el = e.currentTarget as Element;
      const opens = target(el);
      if (!opens) return;
      over = over.filter((a) => a.el !== el && a.el.contains(el));
      over.push({ el, target: opens, beside: beside?.() });
      if (open.value) show();
      else rest();
    },
    pointerleave(e: PointerEvent) {
      const el = e.currentTarget as Element;
      over = over.filter((a) => !el.contains(a.el));
      tips.leave();
    },
  }),
  /** For `v-on`: what a control does, in a line under it. */
  label: (text: string | undefined) => tips.on(() => (text ? { kind: 'label', text } : null)),
  /** For `v-on`: a name in full, where it's cut off. */
  whole: (text: string) =>
    tips.on((el) => (el.scrollWidth > el.clientWidth ? { kind: 'label', text } : null)),
  /** The pointer left an anchor or the tooltip: an open one stays a little, as it may come back. */
  leave() {
    clearTimeout(timer);
    if (open.value) showIn(HIDE_MS);
    else rest();
  },
  /** The pointer is over the tooltip itself. */
  hold() {
    clearTimeout(timer);
  },
  /** The page changed: a tooltip whose anchor is gone goes too. */
  look() {
    if (over.some((a) => !a.el.isConnected)) show();
  },
  close() {
    clearTimeout(timer);
    over = [];
    open.value = null;
  },
};
