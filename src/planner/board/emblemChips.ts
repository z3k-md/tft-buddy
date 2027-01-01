// How many of the emblems' chips the footer has room for, px.

/** A chip's least width, its art and its count; the last one's, which counts the rest; and the gap
 * between two. */
export const CHIP = 84;
export const MORE = 36;
export const CHIP_GAP = 6;

/** How many of `n` chips to show in `width`: all of them, or as many as leave room to count the rest. */
export function chipsIn(width: number, n: number): number {
  const fit = (room: number) => Math.max(0, Math.floor((room + CHIP_GAP) / (CHIP + CHIP_GAP)));
  return n <= fit(width) ? n : fit(width - MORE - CHIP_GAP);
}
