<script setup lang="ts">
  // What acts on the board that's up, in a row over it.
  import { computed } from 'vue';
  import Glyph from './Glyph.vue';
  import type { PlanView } from './planView';
  import { MAX_TABS, type BoardSeen } from './types';
  import type { PlanActions } from './usePlanActions';
  import { CTRL } from '../platform';

  const props = defineProps<{
    plan: PlanView;
    /** How many boards are open. */
    open: number;
    /** The board Snapshot would copy; null hides the button. */
    board: BoardSeen | null;
    actions: PlanActions;
  }>();
  const emit = defineEmits<{
    snapshot: [];
    /** The board is to be named, which saves it. */
    name: [];
  }>();
  const { edit, undo, copyCode, reading } = props.actions;
  const canClear = computed(() => !!props.plan.units.length || !!props.plan.bonus_traits.length);
</script>

<template>
  <div class="board-tools">
    <button
      v-if="board"
      class="tool snapshot"
      :disabled="!board.units || reading"
      :title="board.units ? 'Copy your board in the game' : 'No board seen yet this match'"
      @click="emit('snapshot')"
    >
      <Glyph name="snapshot" /><span>{{ reading ? 'Reading…' : 'Snapshot' }}</span>
    </button>
    <span class="gap" />
    <button
      class="tool star"
      :class="{ saved: plan.saved }"
      :title="plan.saved ? 'Saved · rename' : 'Save'"
      :aria-label="plan.saved ? 'Rename the board' : 'Save the board'"
      @click="emit('name')"
    >
      <Glyph name="star" />
    </button>
    <button
      class="tool"
      :disabled="!plan.units.length || open >= MAX_TABS"
      :title="open >= MAX_TABS ? 'Close a board to duplicate this one' : 'Duplicate the board'"
      aria-label="Duplicate the board"
      @click="edit({ kind: 'duplicate' })"
    >
      <Glyph name="duplicate" />
    </button>
    <button
      class="tool"
      :disabled="!plan.canUndo"
      :title="`Undo (${CTRL}+Z)`"
      aria-label="Undo"
      @click="undo"
    >
      <Glyph name="undo" />
    </button>
    <button
      class="tool"
      :disabled="!canClear"
      title="Clear the board"
      aria-label="Clear the board"
      @click="edit({ kind: 'clear' })"
    >
      <Glyph name="clear" />
    </button>
    <button
      class="tool"
      :class="{ off: !plan.hasCode }"
      title="Copy the team code (paste it in the game's planner)"
      aria-label="Copy the team code"
      @click="copyCode"
    >
      <Glyph name="copy" />
    </button>
  </div>
</template>

<style scoped>
  .board-tools {
    flex: none;
    display: flex;
    gap: 6px;
    margin-bottom: 8px;
  }

  .gap {
    flex: 1;
  }

  .snapshot {
    width: auto;
    gap: 8px;
    padding: 0 12px 0 10px;
  }

  .star:not(.saved) svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
  }

  /* No team code to copy. */
  .off svg {
    opacity: 0.45;
  }
</style>
