// The tick boxes on marked shop cards (src-tauri/src/windows/ticks.rs): what Rust sends, and which clicks
// on them count.

import type { TickBox } from '../contract';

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
