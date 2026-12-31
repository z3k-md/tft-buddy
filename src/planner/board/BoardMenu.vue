<script setup lang="ts">
  // What's done with a board as a whole, under its tab: save it, copy it to a tab of its own, copy
  // its team code. The board needn't be the one that's up. A pick, a click elsewhere or a key closes
  // it, and Esc does only that.
  import { onBeforeUnmount, onMounted } from 'vue';
  import type { OpenBoard } from './boardTabs';
  import Glyph from '../../ui/Glyph.vue';
  import { MAX_TABS } from '../contract/types';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    board: OpenBoard;
    /** How many boards are open. */
    open: number;
    actions: PlanActions;
    /** How far along the tabs' strip it hangs. */
    left: number;
    /** The board's ▾, whose own click closes the menu; null when the tab has none. */
    toggle: Element | null;
  }>();
  const emit = defineEmits<{
    /** The board is to be named, which saves it. */
    name: [];
    close: [];
  }>();
  const { edit, copyCode } = props.actions;

  function press(e: PointerEvent) {
    const at = e.target as Element;
    if (!at.closest('.board-menu') && !props.toggle?.contains(at)) emit('close');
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
  <div
    class="board-menu"
    role="menu"
    :aria-label="board.name"
    :style="{ '--left': `${left}px` }"
    @click="emit('close')"
    @contextmenu.prevent
  >
    <button role="menuitem" class="star" :class="{ saved: board.saved }" @click="emit('name')">
      <Glyph name="star" />{{ board.saved ? 'Rename' : 'Save' }}
    </button>
    <button
      role="menuitem"
      :disabled="board.empty || open >= MAX_TABS"
      :title="open >= MAX_TABS ? 'Close a board to duplicate this one' : undefined"
      @click="edit({ kind: 'duplicate', plan_id: board.plan_id })"
    >
      <Glyph name="duplicate" />Duplicate
    </button>
    <button
      role="menuitem"
      :class="{ off: board.code.kind !== 'ok' }"
      title="Paste it in the game's planner"
      @click="copyCode(board.code)"
    >
      <Glyph name="copy" />Copy team code
    </button>
  </div>
</template>

<style scoped>
  .board-menu {
    --width: 176px;
    position: absolute;
    top: 100%;
    /* Under its tab, but inside the panel: it may stand a little past the strip's end. */
    left: min(var(--left), 100% + 12px - var(--width));
    z-index: 20;
    width: var(--width);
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
