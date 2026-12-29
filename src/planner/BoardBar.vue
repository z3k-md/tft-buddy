<script setup lang="ts">
  // The board's own bar: the open boards, and what acts on the one that's up.
  import { computed } from 'vue';
  import BoardTabs from './BoardTabs.vue';
  import type { OpenBoard } from './boardTabs';
  import type { BoardSeen } from './types';
  import Glyph from './Glyph.vue';
  import type { PlanView } from './planView';
  import type { PlanActions } from './usePlanActions';
  import { CTRL } from '../platform';

  const props = defineProps<{
    plan: PlanView;
    boards: OpenBoard[];
    /** The board Snapshot would copy; null hides the button. */
    board: BoardSeen | null;
    actions: PlanActions;
  }>();
  const emit = defineEmits<{
    snapshot: [];
    /** The search box can have the keyboard back. */
    focusSearch: [];
  }>();
  const { edit, undo, copyCode, reading } = props.actions;
  const canClear = computed(() => !!props.plan.units.length || !!props.plan.bonus_traits.length);
</script>

<template>
  <div class="board-head">
    <BoardTabs :boards="boards" :actions="actions" @focus-search="emit('focusSearch')" />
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
  </div>
</template>

<style scoped>
  .board-head {
    flex: none;
    display: flex;
    align-items: flex-end;
    gap: 10px;
    min-width: 0;
    border-bottom: 1px solid var(--line);
  }

  .board-tools {
    flex: none;
    display: flex;
    gap: 6px;
    padding-bottom: 8px;
  }

  .board-tools .tool {
    width: var(--ctl-lg);
    height: var(--ctl-lg);
  }

  .board-tools .snapshot {
    width: auto;
    gap: 8px;
    padding: 0 12px 0 10px;
  }

  /* No team code to copy. */
  .board-tools .off svg {
    opacity: 0.45;
  }
</style>
