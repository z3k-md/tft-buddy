// The shop marks switch, in the panel's header and on the floating button's right-click. A flip
// shows at once in its own window; Rust then sends the status to the others.

import { readonly, ref, type Ref } from 'vue';

export interface MarksSwitch {
  /** The switch as shown. */
  readonly on: Readonly<Ref<boolean>>;
  /** Takes the switch from a status, unless a flip is still being saved. */
  fromStatus(shopMarks: boolean): void;
  /** Flips the switch at once and saves it; on a refusal it flips back and rethrows. */
  set(on: boolean): Promise<void>;
}

/** A switch that saves through `save`, which resolves to the setting as saved, in the order asked. */
export function createMarksSwitch(save: (on: boolean) => Promise<boolean>): MarksSwitch {
  const on = ref(true);
  let saved = true;
  // While a flip is being saved, what was saved before it would flip the switch back.
  let saving = 0;
  return {
    on: readonly(on),
    fromStatus(shopMarks) {
      if (!saving) on.value = saved = shopMarks;
    },
    async set(next) {
      saving++;
      on.value = next;
      try {
        saved = await save(next);
      } finally {
        if (!--saving) on.value = saved;
      }
    },
  };
}
