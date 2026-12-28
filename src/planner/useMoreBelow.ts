// Whether a scrolling element has more below the fold: a fade at its bottom says so.
import { onBeforeUnmount, onMounted, ref, type Ref } from 'vue';

/**
 * Call in setup. `more` follows the element's own size; call `measure` when it scrolls and when
 * what's in it changes, neither of which changes that.
 */
export function useMoreBelow(el: Readonly<Ref<HTMLElement | null>>) {
  const more = ref(false);
  function measure() {
    const e = el.value;
    more.value = !!e && e.scrollTop + e.clientHeight < e.scrollHeight - 2;
  }
  let observer: ResizeObserver | null = null;
  onMounted(() => {
    observer = new ResizeObserver(measure);
    if (el.value) observer.observe(el.value);
    measure();
  });
  onBeforeUnmount(() => observer?.disconnect());
  return { more, measure };
}
