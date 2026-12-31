// The tick boxes on marked shop cards (src-tauri/src/windows/ticks.rs): what Rust sends, and which clicks
// on them count.

import type { FlagColor } from '../planner/contract/types';

/** The boxes to draw now, each replacing the last whole. */
export const BOXES_EVENT = 'ticks://boxes';

/** One box, placed in fractions of the ticks window. */
export interface TickBox {
  /** The card's slot, 0-4 from the left. */
  index: number;
  unit_id: string;
  /** Only one of the card's variants is planned. */
  ambiguous: boolean;
  /** The colour of the frame it sits on while two plans are lit; null for gold. */
  flag: FlagColor | null;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** A click this soon after a slot's box changed champion was aimed at the last one: a reroll
 * landed under the cursor. */
export const SETTLE_MS = 250;

/** Knows when each slot's box last changed champion, so a reroll never ticks off the wrong one. */
export function createAim() {
  let shown = new Map<number, { unit_id: string; since: number }>();
  return {
    /** The boxes now drawn, at `now` ms. */
    show(boxes: TickBox[], now: number) {
      shown = new Map(
        boxes.map(({ index, unit_id }) => {
          const was = shown.get(index);
          return [index, was?.unit_id === unit_id ? was : { unit_id, since: now }];
        })
      );
    },
    /** Whether a press on slot `index` at `now` was meant for the champion shown there. */
    meant(index: number, now: number): boolean {
      const at = shown.get(index);
      return !!at && now - at.since >= SETTLE_MS;
    },
  };
}
