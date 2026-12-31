// The search box keeps the keyboard: a click leaves it there, and a press is for the search wherever
// the keyboard is, but in another field (a plan's name, the Collab filter). keys.ts says what each
// press does.
import { nextTick, onBeforeUnmount, onMounted, watch, type Ref } from 'vue';
import { isForPage, keyAction, type KeyAction, type KeyContext } from './keys';

const FIELD = 'input, textarea';

/** Call in setup. */
export function useKeyboard(options: {
  /** The search box that's up. */
  box: Readonly<Ref<{ input: HTMLInputElement | null } | null>>;
  /** Something over the planner has the keys. */
  paused: () => boolean;
  /** What is in the search box. */
  search: () => KeyContext;
  act: (action: KeyAction) => void;
}) {
  const { box, paused, search, act } = options;

  function focusSearch() {
    void nextTick(() => box.value?.input?.focus());
  }
  watch(box, focusSearch);
  watch(paused, (is) => is || focusSearch());

  function isOtherField(at: Element | null): boolean {
    const field = at?.closest(FIELD);
    return !!field && field !== box.value?.input;
  }
  /** For a press of the mouse. One away from another field ends its typing. */
  function keepFocus(e: MouseEvent) {
    if (isOtherField(document.activeElement)) return;
    if (!(e.target as Element).closest(FIELD)) e.preventDefault();
  }

  function onKey(e: KeyboardEvent) {
    // Not the active element: a field that ends on this press is already gone.
    if (paused() || isOtherField(e.target as Element)) return;
    const action = keyAction(e, search());
    // Clicks leave the keyboard in the search box, so it's on a button only to go through them.
    const onButton = e.target instanceof HTMLButtonElement;
    if (isForPage(e, action, onButton)) return;
    box.value?.input?.focus();
    if (!action) return;
    e.preventDefault();
    act(action);
  }
  onMounted(() => window.addEventListener('keydown', onKey));
  onBeforeUnmount(() => window.removeEventListener('keydown', onKey));

  return { focusSearch, keepFocus };
}
