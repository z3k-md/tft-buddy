// What the planner tells the player besides the plan: a toast (an edit refused, a code copied)
// that fades on its own, and a storage problem (a restored backup, a failed write) as a banner
// under the header until dismissed.
import { computed, onBeforeUnmount, ref, shallowRef, watch, type Ref } from 'vue';
import type { PlanState } from './contract/types';

export type ToastKind = 'ok' | 'error' | 'info';
export type Toast = (text: string, kind: ToastKind) => void;
/** `n` tells two with the same text apart, so each one animates in. */
export type Note = { text: string; kind: ToastKind; n: number };

/** Call in setup. One toast at a time: a new one replaces the last and restarts the clock. */
export function useToast() {
  const note = shallowRef<Note | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let n = 0;
  const toast: Toast = (text, kind) => {
    note.value = { text, kind, n: ++n };
    clearTimeout(timer);
    timer = setTimeout(() => (note.value = null), kind === 'error' ? 2600 : 2000);
  };
  onBeforeUnmount(() => clearTimeout(timer));
  return { note, toast };
}

/** Call in setup. The state's storage error as a banner until dismissed; a new one shows again. */
export function useStorageNotice(state: Readonly<Ref<PlanState | null>>) {
  const dismissed = ref<string | null>(null);
  const banner = computed(() => {
    const e = state.value?.error ?? null;
    return e && e !== dismissed.value ? e : null;
  });
  // Once the problem clears, the same message coming back is news again.
  watch(
    () => state.value?.error ?? null,
    (e) => {
      if (!e) dismissed.value = null;
    }
  );
  /** A dismissed write failure that still holds changes off disk: a chip in the header. */
  const unsaved = computed(() => {
    const s = state.value;
    return s?.dirty && s.error && !banner.value ? s.error : null;
  });
  function dismiss() {
    dismissed.value = banner.value;
  }
  return { banner, dismiss, unsaved };
}
