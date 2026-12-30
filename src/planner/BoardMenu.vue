<script setup lang="ts">
  // What's done with a board as a whole, under the ▾ on its tab: save it, copy it to a tab of its
  // own, copy its team code. A pick, a click elsewhere or a key closes it, and Esc does only that.
  import { onBeforeUnmount, onMounted } from 'vue';
  import Glyph from './Glyph.vue';
  import type { PlanView } from './planView';
  import { MAX_TABS } from './types';
  import type { PlanActions } from './usePlanActions';

  const props = defineProps<{
    plan: PlanView;
    /** How many boards are open. */
    open: number;
    actions: PlanActions;
    /** The ▾ it hangs from, whose own click closes it. */
    from: Element | null;
  }>();
  const emit = defineEmits<{
    /** The board is to be named, which saves it. */
    name: [];
    close: [];
  }>();
  const { edit, copyCode } = props.actions;

  function press(e: PointerEvent) {
    const at = e.target as Element;
    if (!at.closest('.board-menu') && !props.from?.contains(at)) emit('close');
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
    emit('close');
  }
  onMounted(() => {
    window.addEventListener('pointerdown', press, true);
    window.addEventListener('keydown', key, true);
  });
  onBeforeUnmount(() => {
    window.removeEventListener('pointerdown', press, true);
    window.removeEventListener('keydown', key, true);
  });
</script>

<template>
  <div class="board-menu" role="menu" aria-label="Board" @click="emit('close')">
    <button role="menuitem" class="star" :class="{ saved: plan.saved }" @click="emit('name')">
      <Glyph name="star" />{{ plan.saved ? 'Rename' : 'Save' }}
    </button>
    <button
      role="menuitem"
      :disabled="!plan.units.length || open >= MAX_TABS"
      :title="open >= MAX_TABS ? 'Close a board to duplicate this one' : undefined"
      @click="edit({ kind: 'duplicate' })"
    >
      <Glyph name="duplicate" />Duplicate
    </button>
    <button
      role="menuitem"
      :class="{ off: !plan.hasCode }"
      title="Paste it in the game's planner"
      @click="copyCode"
    >
      <Glyph name="copy" />Copy team code
    </button>
  </div>
</template>

<style scoped>
  .board-menu {
    position: absolute;
    top: 100%;
    z-index: 20;
    width: 176px;
    padding: 4px;
    border: 1px solid var(--gold-line);
    background: #121924;
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.6);
  }

  button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: var(--ctl);
    padding: 0 9px;
    border: 0;
    background: none;
    color: var(--text);
    font-size: var(--fs-small);
    font-weight: 600;
    white-space: nowrap;
  }

  button:hover:not(:disabled) {
    background: var(--accent-dim);
  }

  svg {
    width: 17px;
    height: 17px;
    color: var(--accent);
  }

  .star:not(.saved) svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
  }

  /* No team code to copy: a click says why. */
  .off {
    opacity: 0.45;
  }
</style>
