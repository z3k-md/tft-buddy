/**
 * The height the planner page is laid out for. The panel zooms the page from this to its window's
 * height, so a smaller number draws everything larger in the same window: 728 is one zoom step
 * (110%) over the 800-pixel window the panel opens at, giving a 1127×728 page.
 */
const DESIGN_H = 728;

/** The page's style in a window of this size, which it fills. */
export function fitPage(width: number, height: number) {
  const zoom = Math.max(0.5, height / DESIGN_H);
  return { zoom: `${zoom}`, width: `${width / zoom}px`, height: `${height / zoom}px` };
}
