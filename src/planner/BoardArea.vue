<script setup lang="ts">
  // The right side of the planner: the plan's bar, its traits beside the board, what it adds up to,
  // and the item builds of the champion clicked on it.
  import { computed, ref, watch } from 'vue';
  import { followSelected, type Selected } from './board';
  import BoardBar from './BoardBar.vue';
  import type { OpenBoard } from './boardTabs';
  import BoardFooter from './BoardFooter.vue';
  import type { PlannerBridge } from './bridge';
  import type { CatalogIndex } from './catalog';
  import HexBoard from './HexBoard.vue';
  import ItemStrip from './ItemStrip.vue';
  import type { PlanView } from './planView';
  import TraitColumn from './TraitColumn.vue';
  import type { BoardSeen } from './types';
  import type { Browser } from './useBrowser';
  import type { PlanActions } from './usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    boards: OpenBoard[];
    /** The board Snapshot would copy. */
    board: BoardSeen | null;
    /** The champions ticked off this match. */
    done: ReadonlySet<string>;
    /** The items with builds; null without a stats pack. */
    items: readonly string[] | null;
    browser: Browser;
    actions: PlanActions;
    bridge: PlannerBridge;
  }>();
  const emit = defineEmits<{
    snapshot: [];
    /** The search box can have the keyboard back. */
    focusSearch: [];
  }>();
  const { pinned, hovered, lit, pin } = props.browser;
  const { edit, adjustEmblem, resume } = props.actions;

  /** Where the lit trait's units are in the plan; null lights every one. */
  const highlight = computed(() =>
    lit.value ? (props.plan.byTrait.get(lit.value)?.contributors ?? []) : null
  );

  /** The champion the item strip is about. */
  const selected = ref<Selected | null>(null);
  function select(i: number) {
    if (!props.items) return;
    const u = props.plan.units.at(i);
    selected.value = !u || selected.value?.i === i ? null : { i, id: u.unit_id, hex: u.hex };
  }
  watch(
    () => props.plan,
    (plan, was) => {
      if (plan.id !== was.id) selected.value = null;
      else if (selected.value) selected.value = followSelected(plan.units, selected.value);
    }
  );
  watch(
    () => props.items,
    (items) => {
      if (!items) selected.value = null;
    }
  );

  defineExpose({
    /** Esc: lets go of the champion clicked; false when there is none. */
    deselect(): boolean {
      const had = !!selected.value;
      selected.value = null;
      return had;
    },
  });
</script>

<template>
  <section class="board-area">
    <BoardBar
      :plan="plan"
      :boards="boards"
      :board="board"
      :actions="actions"
      @snapshot="emit('snapshot')"
      @focus-search="emit('focusSearch')"
    />
    <div class="board-row">
      <TraitColumn
        :tallies="plan.tallies"
        :pinned="pinned"
        @hover="(id) => (hovered = id)"
        @pin="pin"
      />
      <div class="board-col">
        <HexBoard
          :index="index"
          :units="plan.units"
          :summons="plan.summons"
          :tallies="plan.tallies"
          :highlight="highlight"
          :selected="items ? (selected?.i ?? null) : undefined"
          :done="done"
          @place="(i, hex) => edit({ kind: 'place', index: i, hex })"
          @swap="(a, b) => edit({ kind: 'swap', a, b })"
          @place-summon="(i, hex) => edit({ kind: 'place_summon', index: i, hex })"
          @remove="(i) => edit({ kind: 'remove', index: i })"
          @select="select"
          @resume="resume"
        />
        <BoardFooter :index="index" :plan="plan" @adjust="adjustEmblem" />
        <ItemStrip
          v-if="items"
          :index="index"
          :bridge="bridge"
          :unit-id="selected?.id ?? null"
          :has-units="!!plan.units.length"
          :items="items"
          @close="selected = null"
        />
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

  /* The plan's traits in a column beside the board (TraitColumn.vue), then the board. */
  .board-row {
    flex: 1;
    display: flex;
    gap: 8px;
    min-height: 0;
  }

  .board-col {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
</style>
