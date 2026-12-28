// The shop marks switch, shared by every place in a window that shows it: the panel's header,
// Settings and the floating button. A flip shows at once everywhere in the window; Rust then
// sends the status to the other windows.

import { readonly, ref, type Ref } from 'vue';

export interface MarksSwitch {
  /** The switch as shown. */
  readonly on: Readonly<Ref<boolean>>;
  /** Takes the switch from a status, unless a flip is still being saved. */
  fromStatus(shopMarks: boolean): void;
  /** Flips the switch at once and saves it; on a refusal it flips back and rethrows. */
  set(on: boolean): Promise<void>;
}

/** A switch that saves through `save`, which resolves to the setting as saved. */
export function createMarksSwitch(save: (on: boolean) => Promise<boolean>): MarksSwitch {
  const on = ref(true);
  // While a flip is being saved, a status sent before it would flip the switch back.
  let saving = 0;
  return {
    on: readonly(on),
    fromStatus(shopMarks) {
      if (saving === 0) on.value = shopMarks;
    },
    async set(next) {
      saving++;
      on.value = next;
      try {
        on.value = await save(next);
      } catch (e) {
        on.value = !next;
        throw e;
      } finally {
        saving--;
      }
    },
  };
}
