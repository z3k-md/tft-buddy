// A champion dragged from the roster (or a search row) toward the board. ResultList presses,
// moves and releases it; HexBoard aims it (board.ts `aimRosterDrop`: the hex it would land on
// and what dropping there does); DragGhost draws the portrait under the pointer; the release
// says what to drop where. A press is a click until the pointer moves DRAG_THRESHOLD away.
//
// The press and the aim are kept apart: the board's aim follows the press, so an aim written
// into the press would set the board aiming again.
import { computed, shallowRef } from 'vue';
import { sameHex, type RosterAim } from './board';
import type { Hex } from './types';

/** How far, in client pixels, the pointer moves before a press becomes a drag. */
export const DRAG_THRESHOLD = 4;

/** What a drag reads from a pointer event. */
export type Pointer = Pick<PointerEvent, 'pointerId' | 'clientX' | 'clientY'>;

export interface RosterPress {
  unitId: string;
  /** The pointer, in client pixels. */
  x: number;
  y: number;
  /** The CSS zoom over the page: client pixels divided by it are page pixels. */
  zoom: number;
  /** Past the threshold: a click until then. */
  moved: boolean;
}

const NO_AIM: RosterAim = { hex: null, verdict: 'none', bumps: [] };

const press = shallowRef<RosterPress | null>(null);
const aimed = shallowRef<RosterAim>(NO_AIM);
let pointerId = -1;
let startX = 0;
let startY = 0;

function sameAim(a: RosterAim, b: RosterAim) {
  return (
    a.verdict === b.verdict &&
    (a.hex && b.hex ? sameHex(a.hex, b.hex) : a.hex === b.hex) &&
    a.bumps.join() === b.bumps.join()
  );
}

function clear() {
  press.value = null;
  aimed.value = NO_AIM;
}

export const rosterDrag = {
  /** The press, or null. */
  state: computed(() => press.value),
  /** Where the board aims it; nothing until the board does. */
  target: computed(() => aimed.value),
  /** The portrait under the pointer, page pixels; null until the press is a drag. */
  ghost: computed(() => {
    const p = press.value;
    if (!p?.moved) return null;
    return {
      unitId: p.unitId,
      left: p.x / p.zoom,
      top: p.y / p.zoom,
    };
  }),

  /** A press on a champion; forgets any earlier aim. */
  begin(unitId: string, e: Pointer, zoom: number) {
    pointerId = e.pointerId;
    startX = e.clientX;
    startY = e.clientY;
    press.value = { unitId, x: e.clientX, y: e.clientY, zoom, moved: false };
    aimed.value = NO_AIM;
  },

  /** The pressing pointer moved (others are ignored). */
  move(e: Pointer) {
    const p = press.value;
    if (!p || e.pointerId !== pointerId) return;
    if (!p.moved && Math.hypot(e.clientX - startX, e.clientY - startY) < DRAG_THRESHOLD) return;
    press.value = { ...p, moved: true, x: e.clientX, y: e.clientY };
  },

  /** The board's aim: ignored until the press is a drag. The same aim again changes nothing, so
   * the board re-renders only when the pointer reaches another hex. */
  aim(a: RosterAim) {
    if (press.value?.moved && !sameAim(a, aimed.value)) aimed.value = a;
  },

  /**
   * The pressing pointer let go: `dragged` once the press had moved (the click that follows is
   * not an add), and what to drop where when it was aimed at hexes it fits. Another pointer's
   * release changes nothing.
   */
  finish(e: Pointer): { dragged: boolean; drop: { unitId: string; hex: Hex } | null } {
    const p = press.value;
    if (!p || e.pointerId !== pointerId) return { dragged: false, drop: null };
    const a = aimed.value;
    clear();
    if (!p.moved) return { dragged: false, drop: null };
    const hex = a.verdict === 'place' || a.verdict === 'bump' ? a.hex : null;
    return { dragged: true, drop: hex ? { unitId: p.unitId, hex } : null };
  },

  cancel() {
    clear();
  },
};
