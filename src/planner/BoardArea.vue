<script setup lang="ts">
  // The right side of the planner: the boards' bar, then the traits of the one that's up beside it
  // and what it adds up to, or a ranked comp tried in its place.
  import { computed } from 'vue';
  import BoardBar from './BoardBar.vue';
  import type { OpenBoard } from './boardTabs';
  import BoardFooter from './BoardFooter.vue';
  import type { CatalogIndex } from './catalog';
  import CompPreview from './CompPreview.vue';
  import HexBoard from './HexBoard.vue';
  import type { PlanView } from './planView';
  import type { Preview } from './preview';
  import type { Term } from './statsTypes';
  import TraitColumn from './TraitColumn.vue';
  import type { BoardSeen } from './types';
  import type { PlanActions } from './usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    boards: OpenBoard[];
    /** The board Snapshot would copy. */
    board: BoardSeen | null;
    /** The champions ticked off this match. */
    done: ReadonlySet<string>;
    preview: Preview;
    /** What's searched: its champions are ringed, and its trait's lit. */
    terms: readonly Term[];
    /** The trait the pointer is on, in a list. */
    light: string | null;
    actions: PlanActions;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{
    snapshot: [];
    light: [traitId: string | null];
    /** A champion clicked. */
    ask: [unitId: string];
    /** A trait clicked, with the count it's at. */
    askTrait: [traitId: string, count: number];
    /** The comp tried becomes a board. */
    keep: [];
    /** The search box can have the keyboard back. */
    focusSearch: [];
  }>();
  const { edit, adjustEmblem, resume } = props.actions;
  const { comp, close } = props.preview;

  const searched = computed(() => props.terms.findLast((t) => t.kind === 'trait')?.id ?? null);
  /** Where the lit trait's units are in the plan; null lights every one. */
  const highlight = computed(() => {
    const own = searched.value && props.plan.byTrait.get(searched.value);
    if (props.light) return props.plan.byTrait.get(props.light)?.contributors ?? [];
    return own ? own.contributors : null;
  });
  const selected = computed(
    () => new Set(props.terms.flatMap((t) => (t.kind === 'unit' ? [t.id] : [])))
  );
</script>

<template>
  <section class="board-area">
    <BoardBar
      :plan="plan"
      :boards="boards"
      :board="board"
      :trying="comp?.name ?? null"
      :actions="actions"
      @snapshot="emit('snapshot')"
      @keep="emit('keep')"
      @back="close"
      @focus-search="emit('focusSearch')"
    />
    <CompPreview
      v-if="comp"
      :index="index"
      :preview="preview"
      :mine="plan.copies"
      :style-at="styleAt"
      @ask="(id) => emit('ask', id)"
      @ask-trait="(id, count) => emit('askTrait', id, count)"
    />
    <div v-else class="board-row">
      <TraitColumn
        :tallies="plan.tallies"
        :pinned="searched"
        @hover="(id) => emit('light', id)"
        @pin="(id) => emit('askTrait', id, plan.byTrait.get(id)?.count ?? 0)"
      />
      <div class="board-col">
        <HexBoard
          :index="index"
          :units="plan.units"
          :summons="plan.summons"
          :tallies="plan.tallies"
          :highlight="highlight"
          :selected="selected"
          :done="done"
          @place="(i, hex) => edit({ kind: 'place', index: i, hex })"
          @swap="(a, b) => edit({ kind: 'swap', a, b })"
          @place-summon="(i, hex) => edit({ kind: 'place_summon', index: i, hex })"
          @remove="(i) => edit({ kind: 'remove', index: i })"
          @select="(i) => emit('ask', plan.units[i].unit_id)"
          @resume="resume"
        />
        <BoardFooter :index="index" :plan="plan" @adjust="adjustEmblem" />
      </div>
    </div>
  </section>
</template>

<style scoped>
  .board-area {
    grid-area: board;
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    min-height: 0;
    /* As much clear of the window's gold frame on the right as of the divider on the left. */
    padding: 14px 24px 14px 18px;
  }

  /* The traits in a column beside the board (TraitColumn.vue), then the board. */
  .board-area :deep(.board-row) {
    flex: 1;
    display: flex;
    gap: 8px;
    min-height: 0;
  }

  .board-area :deep(.board-col) {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
</style>
