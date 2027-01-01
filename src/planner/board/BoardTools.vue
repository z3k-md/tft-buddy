<script setup lang="ts">
  // Over the board that's up: how it placed in ranked games, and what changes it. What's done with it
  // as a whole is on its tab (BoardMenu.vue).
  import { computed } from 'vue';
  import Average from '../parts/Average.vue';
  import Glyph from '../../ui/Glyph.vue';
  import { fmtGames } from '../../ui/numbers';
  import type { PlanView } from '../planView';
  import type { BoardSeen, Breakdown } from '../../contract';
  import type { PlanActions } from '../usePlanActions';
  import { CTRL } from '../../platform';
  import { tips } from '../tips/tips';

  const props = defineProps<{
    plan: PlanView;
    /** The board Snapshot would copy; null hides the button. */
    board: BoardSeen | null;
    /** Null while there's nothing to say of it. */
    breakdown: Breakdown | null;
    /** It's still the last board's. */
    busy: boolean;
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
      :aria-busy="busy"
      v-on="
        tips.label(
          breakdown.exact
            ? 'Ranked games with exactly this board'
            : 'Ranked games with a champion or two different'
        )
      "
    >
      <Average :of="breakdown.avg_place" />
      {{ breakdown.exact ? '' : '≈ ' }}{{ fmtGames(breakdown.games, true) }}
    </span>
    <!-- The tooltip isn't the button's own: it says why that's off. -->
    <span
      v-if="board"
      class="why"
      v-on="
        tips.label(board.units ? 'Copy your board in the game' : 'No board seen yet this match')
      "
    >
      <button class="tool" :disabled="!board.units || reading" @click="emit('snapshot')">
        <Glyph name="snapshot" /><span>{{ reading ? 'Reading…' : 'Snapshot' }}</span>
      </button>
    </span>
    <button
      class="tool"
      :disabled="!plan.canUndo"
      v-on="tips.label(`Undo (${CTRL}+Z)`)"
      @click="undo"
    >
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

  /* As what's under the board (BoardStats.vue): only a slow one dims it. */
  .placed[aria-busy='true'] {
    opacity: 0.5;
    transition: opacity 0s 0.25s;
  }

  .placed .average {
    font-size: 22px;
  }

  .why {
    display: flex;
  }

  .tool {
    width: auto;
    gap: 8px;
    padding: 0 12px 0 10px;
  }

  .tool:disabled {
    /* A press on it is the page's, which leaves the keyboard in the search. */
    pointer-events: none;
  }
</style>
