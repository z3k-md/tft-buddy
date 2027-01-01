// How wide an element is, for what's laid out by it.
import { onBeforeUnmount, ref, watch, type Ref } from 'vue';

/** Call in setup. `before` stands until the element is there and measured; while it's hidden, the
 * width it had does, so that it comes back as it was. */
export function useWidth(el: Readonly<Ref<HTMLElement | null>>, before: number) {
  const width = ref(before);
  // A frame later: what's laid out by it may change its height, which must not feed back into the
  // same observer pass.
  const observer = new ResizeObserver(([e]) => {
    const w = Math.round(e.contentRect.width);
    if (w && w !== width.value) requestAnimationFrame(() => (width.value = w));
  });
  watch(el, (now) => {
    observer.disconnect();
    if (now) observer.observe(now);
  });
  onBeforeUnmount(() => observer.disconnect());
  return width;
}
