// A click that loses something asks first: another on the same thing, soon after, is the answer.
import { onBeforeUnmount, onDeactivated, ref } from 'vue';

export function useSure() {
  /** What was clicked once. */
  const asking = ref<string | null>(null);
  let timer = 0;
  function letGo() {
    clearTimeout(timer);
    asking.value = null;
  }
  onBeforeUnmount(letGo);
  onDeactivated(letGo);

  /** Whether a click on `id` is the second; the first asks. */
  function sure(id: string): boolean {
    const again = asking.value === id;
    letGo();
    if (again) return true;
    asking.value = id;
    timer = window.setTimeout(letGo, 2500);
    return false;
  }
  return { asking, sure, letGo };
}
