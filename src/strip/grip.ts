// The plan strip's grip: how much larger the player wants the strip as they drag its bottom-right
// corner. The strip keeps its shape, so the pointer's way along its diagonal is what counts.

/** The size wanted against the size (`w` by `h`) the strip had when the grip was pressed, with the
 * pointer moved by (`dx`, `dy`) since, all in the same pixels. */
export function wanted(w: number, h: number, dx: number, dy: number): number {
  return Math.max(0, 1 + (dx * w + dy * h) / (w * w + h * h));
}
