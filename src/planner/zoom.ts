// The CSS zoom over an element, and where it is on screen, the same in every WebView. The panel
// zooms its page to the game's size (PanelView.vue), pointer events count in client pixels, and
// layout counts in the page's own. A Mac's WebKit has no `currentCSSZoom` (27.2), and an older one
// (17.4, macOS 14's) leaves the zoom out of client rects.

/** How many client pixels one of the element's own is. */
export function cssZoom(el: Element): number {
  if (el.currentCSSZoom) return el.currentCSSZoom;
  let zoom = 1;
  for (let e: Element | null = el; e; e = e.parentElement) {
    zoom *= Number(getComputedStyle(e).zoom) || 1;
  }
  return zoom;
}

/** Whether client rects leave the zoom out here; null until it's been measured. */
let unzoomed: boolean | null = null;
function rectsUnzoomed(): boolean {
  if (unzoomed === null) {
    const probe = document.createElement('div');
    probe.style.cssText = 'position:absolute;width:10px;zoom:2';
    // Outside the page's own zoom.
    document.body.append(probe);
    unzoomed = probe.getBoundingClientRect().width < 15;
    probe.remove();
  }
  return unzoomed;
}

/** The element's box in client pixels, as pointer events count. */
export function clientRect(el: Element): DOMRect {
  const r = el.getBoundingClientRect();
  if (el.currentCSSZoom || !rectsUnzoomed()) return r;
  const zoom = cssZoom(el);
  return new DOMRect(r.x * zoom, r.y * zoom, r.width * zoom, r.height * zoom);
}
