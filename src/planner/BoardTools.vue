<script setup lang="ts">
  // What changes the board that's up, over its right end. What's done with it as a whole is on its
  // tab (BoardMenu.vue).
  import { computed } from 'vue';
  import Glyph from './Glyph.vue';
  import type { PlanView } from './planView';
  import type { BoardSeen } from './types';
  import type { PlanActions } from './usePlanActions';
  import { CTRL } from '../platform';

  const props = defineProps<{
    plan: PlanView;
    /** The board Snapshot would copy; null hides the button. */
    board: BoardSeen | null;
    actions: PlanActions;
  }>();
  const emit = defineEmits<{
    snapshot: [];
  }>();
  const { edit, undo, reading } = props.actions;
  const canClear = computed(() => !!props.plan.units.length || !!props.plan.bonus_traits.length);
</script>

<template>
  <div class="board-tools">
    <button
      v-if="board"
      class="tool"
      :disabled="!board.units || reading"
      :title="board.units ? 'Copy your board in the game' : 'No board seen yet this match'"
      @click="emit('snapshot')"
    >
      <Glyph name="snapshot" /><span>{{ reading ? 'Reading…' : 'Snapshot' }}</span>
    </button>
    <button class="tool" :disabled="!plan.canUndo" :title="`Undo (${CTRL}+Z)`" @click="undo">
      <Glyph name="undo" /><span>Undo</span>
    </button>
    <button class="tool" :disabled="!canClear" @click="edit({ kind: 'clear' })">
      <Glyph name="clear" /><span>Clear</span>
    </button>
  </div>
</template>

<style scoped>
  .board-tools {
    flex: none;
    display: flex;
    justify-content: flex-end;
    gap: 6px;
    margin-bottom: 8px;
  }

  .tool {
    width: auto;
    gap: 8px;
    padding: 0 12px 0 10px;
  }
</style>
