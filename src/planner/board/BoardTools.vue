<script setup lang="ts">
  // Over the board that's up: how it placed in ranked games, and what changes it. What's done with it
  // as a whole is on its tab (BoardMenu.vue).
  import { computed } from 'vue';
  import Average from '../parts/Average.vue';
  import Glyph from '../../ui/Glyph.vue';
  import { plural } from '../messages';
  import type { PlanView } from '../planView';
  import { fmtCount } from '../stats';
  import type { Breakdown } from '../contract/statsTypes';
  import type { BoardSeen } from '../contract/types';
  import type { PlanActions } from '../usePlanActions';
  import { CTRL } from '../../platform';

  const props = defineProps<{
    plan: PlanView;
    /** The board Snapshot would copy; null hides the button. */
    board: BoardSeen | null;
    /** Null while there's nothing to say of it. */
    breakdown: Breakdown | null;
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
    <span
      v-if="breakdown"
      class="placed"
      :title="
        breakdown.exact
          ? 'Ranked games with exactly this board'
          : 'Ranked games with a champion or two different'
      "
    >
      <Average :of="breakdown.avg_place" />
      {{ breakdown.exact ? '' : '≈ ' }}{{ fmtCount(breakdown.games, true) }}
      {{ plural(breakdown.games, 'game') }}
    </span>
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
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    margin-bottom: 8px;
  }

  .placed {
    display: flex;
    align-items: baseline;
    gap: 7px;
    margin-right: auto;
    color: var(--muted);
    font-size: var(--fs-small);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .placed .average {
    font-size: 22px;
  }

  .tool {
    width: auto;
    gap: 8px;
    padding: 0 12px 0 10px;
  }
</style>
