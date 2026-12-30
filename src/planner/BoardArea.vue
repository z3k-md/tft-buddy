<script setup lang="ts">
  // The right side of the planner: the boards' tabs, then the traits of the one that's up beside it
  // and what it adds up to, with the routes to Smeech under it when asked, or a ranked comp tried in
  // its place.
  import { computed, ref, shallowRef, toRef, watch } from 'vue';
  import { withJoining } from './board';
  import type { OpenBoard } from './boardTabs';
  import BoardFooter from './BoardFooter.vue';
  import BoardTabs from './BoardTabs.vue';
  import BoardTools from './BoardTools.vue';
  import type { PlannerBridge } from './bridge';
  import type { CatalogIndex } from './catalog';
  import CompPreview from './CompPreview.vue';
  import HexBoard from './HexBoard.vue';
  import type { PlanView } from './planView';
  import type { Preview } from './preview';
  import { SMEECH, type Route } from './routes';
  import type { Term } from './statsTypes';
  import { tallyTraits } from './tally';
  import TraitColumn from './TraitColumn.vue';
  import type { BoardSeen, PlanUnit } from './types';
  import UnlockRoutes from './UnlockRoutes.vue';
  import type { PlanActions } from './usePlanActions';
  import { useRoutes } from './useRoutes';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    boards: OpenBoard[];
    /** The board Snapshot would copy. */
    board: BoardSeen | null;
    /** Everyone the player had at the last snapshot, bench too, with their best star. */
    held: ReadonlyMap<string, number>;
    /** The champions ticked off this match. */
    done: ReadonlySet<string>;
    preview: Preview;
    /** What's searched: its champions are ringed, and its trait's lit. */
    terms: readonly Term[];
    /** The trait the pointer is on, in a list. */
    light: string | null;
    actions: PlanActions;
    bridge: PlannerBridge;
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

  /** The board being named, on its tab. */
  const naming = ref<string | null>(null);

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

  const routes = useRoutes({
    index: toRef(props, 'index'),
    plan: toRef(props, 'plan'),
    held: toRef(props, 'held'),
  });
  const pointed = ref<Route | null>(null);
  watch([routes.open, comp], () => (pointed.value = null));
  // The row under the pointer stays when its route is in the next answer too.
  watch(routes.found, (now) => {
    const team = pointed.value?.team.join();
    pointed.value = now?.find((r) => r.team.join() === team) ?? null;
  });

  /** The route the pointer is on, as the board shows it. */
  interface Shown {
    units: PlanUnit[];
    /** Where in `units` those who sit out are. */
    sits: ReadonlySet<number>;
    joins: ReadonlyMap<string, 'buy' | 'bench'>;
    tallies: ReturnType<typeof tallyTraits>;
  }
  const shown = shallowRef<Shown | null>(null);
  watch(pointed, async (route, _, onCleanup) => {
    let current = true;
    onCleanup(() => (current = false));
    if (!route) return void (shown.value = null);
    const { units, summons, bonus_traits } = props.plan;
    const joins = new Map([
      ...route.bench.map((id) => [id, 'bench'] as const),
      ...route.buys.map((b) => [b.id, 'buy'] as const),
    ]);
    // Without places the board shows only who sits out.
    const [hexes] = await props.bridge.arrange([[...joins.keys()]]).catch(() => [[]]);
    if (!current) return;
    const joining = [...joins.keys()].map((unit_id, i) => ({ unit_id, hex: hexes[i] ?? null }));
    // Of a champion's copies, the last go first.
    const sits = new Set(units.flatMap((u, i) => (u.unit_id === SMEECH ? [i] : [])));
    for (const id of route.sits)
      sits.add(units.findLastIndex((u, i) => u.unit_id === id && !sits.has(i)));
    const team = route.team.map((unit_id) => ({ unit_id, hex: null }));
    shown.value = {
      units: withJoining(units, summons, joining),
      sits,
      joins,
      tallies: tallyTraits(props.index, team, bonus_traits, props.styleAt, props.held),
    };
  });

  function hold({ team }: Route) {
    const board = { unit_ids: team, bonus_traits: props.plan.bonus_traits };
    void props.actions.holdRoute(`${props.index.nameOf(SMEECH)} route`, board);
  }
</script>

<template>
  <section class="board-area">
    <BoardTabs
      v-model:naming="naming"
      :boards="boards"
      :trying="comp?.name ?? null"
      :actions="actions"
      @back="close"
      @focus-search="emit('focusSearch')"
    />
    <CompPreview
      v-if="comp"
      :index="index"
      :preview="preview"
      :mine="plan.copies"
      :held="held"
      :style-at="styleAt"
      @keep="emit('keep')"
      @back="close"
      @ask="(id) => emit('ask', id)"
      @ask-trait="(id, count) => emit('askTrait', id, count)"
    />
    <div v-else class="board-row">
      <TraitColumn
        :tallies="shown?.tallies ?? plan.tallies"
        :pinned="searched"
        @hover="(id) => emit('light', id)"
        @pin="(id) => emit('askTrait', id, plan.byTrait.get(id)?.count ?? 0)"
      />
      <div class="board-col">
        <BoardTools
          :plan="plan"
          :open="boards.length"
          :board="board"
          :actions="actions"
          @snapshot="emit('snapshot')"
          @name="naming = plan.id"
        />
        <HexBoard
          :index="index"
          :units="shown?.units ?? plan.units"
          :summons="plan.summons"
          :tallies="plan.tallies"
          :highlight="highlight"
          :selected="selected"
          :done="done"
          :sits="shown?.sits"
          :joins="shown?.joins"
          :fixed="!!shown"
          @place="(i, hex) => edit({ kind: 'place', index: i, hex })"
          @swap="(a, b) => edit({ kind: 'swap', a, b })"
          @place-summon="(i, hex) => edit({ kind: 'place_summon', index: i, hex })"
          @remove="(i) => edit({ kind: 'remove', index: i })"
          @select="(i) => emit('ask', plan.units[i].unit_id)"
          @resume="resume"
        />
        <BoardFooter :index="index" :plan="plan" :routes="routes" @adjust="adjustEmblem" />
        <UnlockRoutes
          v-if="routes.open.value && plan.teamSize"
          :index="index"
          :routes="routes"
          :style-at="styleAt"
          @show="(route) => (pointed = route)"
          @hold="hold"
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
    padding: 10px 24px 14px 18px;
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
