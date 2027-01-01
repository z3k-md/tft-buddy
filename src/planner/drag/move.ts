// What letting go of a dragged champion would do: the board works it out (board.ts) and draws it
// under the pointer.
import type { Hex } from '../../contract';

export type Move =
  | { verdict: 'place'; target: Hex }
  /** The unit at `with` makes way: to the hex this one leaves, or, for one from the roster, to one
   * Rust picks. */
  | { verdict: 'swap'; target: Hex; with: number }
  /** It can't go there. */
  | { verdict: 'bad'; target: Hex }
  /** Nothing: it's off the hexes, or over its own. */
  | { verdict: 'none' };

/** The same aim again: to draw it anew would render the board at every move of the pointer. */
export const sameMove = (a: Move, b: Move) => JSON.stringify(a) === JSON.stringify(b);
