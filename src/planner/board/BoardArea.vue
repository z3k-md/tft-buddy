<script setup lang="ts">
  // The right side of the planner: the boards' tabs, then the traits of the one that's up beside it
  // and what it adds up to. Under it is what the ranked boards say of it, or, when asked, the routes
  // to Smeech or the boards to end on with Sona.
  import { computed, ref, toRef } from 'vue';
  import type { OpenBoard } from './boardTabs';
  import BoardFooter from './BoardFooter.vue';
  import BoardStats from './BoardStats.vue';
  import BoardTabs from './BoardTabs.vue';
  import BoardTools from './BoardTools.vue';
  import { useBoardView, type Under } from './boardView';
  import { useBreakdown } from './breakdown';
  import type { PlannerBridge } from '../contract/bridge';
  import type { CatalogIndex } from '../catalog';
  import FinishList from './FinishList.vue';
  import HexBoard from './HexBoard.vue';
  import type { PlanView } from '../planView';
  import { SMEECH, type Route } from './routes';
  import type { OverviewPack, Term } from '../contract/statsTypes';
  import TraitColumn from './TraitColumn.vue';
  import type { BoardSeen, CollabStatus } from '../contract/types';
  import UnlockRoutes from './UnlockRoutes.vue';
  import { useFinishes, type FinishRow } from './useFinishes';
  import type { PlanActions } from '../usePlanActions';
  import { useRoutes } from './useRoutes';

  const props = defineProps<{
    /** False while Explorer is over it. */
    visible: boolean;
    index: CatalogIndex;
    plan: PlanView;
    boards: OpenBoard[];
    /** The board Snapshot would copy. */
    board: BoardSeen | null;
    /** Everyone the player had at the last snapshot, bench too, with their best star. */
    held: ReadonlyMap<string, number>;
    /** The match's Collab group, as far as it's known. */
    collab: CollabStatus | null;
    /** The champions ticked off this match. */
    done: ReadonlySet<string>;
    pack: OverviewPack | null;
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
    /** The search box can have the keyboard back. */
    focusSearch: [];
  }>();
  const { edit, adjustEmblem, resume } = props.actions;

  const searched = computed(() => props.terms.findLast((t) => t.kind === 'trait')?.id ?? null);
  const selected = computed(
    () => new Set(props.terms.flatMap((t) => (t.kind === 'unit' ? [t.id] : [])))
  );

  const index = toRef(props, 'index');
  const plan = toRef(props, 'plan');
  const held = toRef(props, 'held');
  /** What the player asked to have under the board. */
  const asked = ref<Under>('stats');
  const routes = useRoutes({ open: computed(() => asked.value === 'routes'), index, plan, held });
  const finishes = useFinishes({
    open: computed(() => asked.value === 'finishes'),
    index,
    plan,
    collab: toRef(props, 'collab'),
    held,
    bridge: props.bridge,
  });
  /** What's there. A list that has nothing to list for now is back once it has. */
  const under = computed({
    get() {
      if (asked.value === 'routes' && !props.plan.teamSize) return 'stats';
      if (asked.value === 'finishes' && !finishes.available.value) return 'stats';
      return asked.value;
    },
    set: (list) => (asked.value = list),
  });
  const { breakdown, busy } = useBreakdown({
    visible: toRef(props, 'visible'),
    plan,
    pack: toRef(props, 'pack'),
    bridge: props.bridge,
  });
  const { view, point } = useBoardView({
    index,
    plan,
    breakdown,
    held,
    under,
    routes,
    finishes,
    bridge: props.bridge,
    styleAt: props.styleAt,
  });
  /** What the ranked boards say of the plan, while it's the plan that's on the board. */
  const placed = computed(() => (view.value.kind === 'plan' ? breakdown.value : null));
  /** The traits of who stands on the board. A route starts with the plan's own units. */
  const standing = computed(() =>
    view.value.kind === 'finish' ? view.value.tallies : props.plan.tallies
  );
  /** Where the lit trait's units are on the board; null lights every one. */
  const highlight = computed(() => {
    const of = (id: string) => standing.value.find((t) => t.trait.id === id)?.contributors;
    if (props.light) return of(props.light) ?? [];
    return (searched.value && of(searched.value)) || null;
  });

  function hold({ team }: Route) {
    const board = { unit_ids: team, bonus_traits: props.plan.bonus_traits };
    void props.actions.holdRoute(`${props.index.nameOf(SMEECH)} route`, board);
  }
  function holdFinish({ unit_ids }: FinishRow) {
    const name = `${props.index.nameOf(finishes.sona.value ?? '')} board`;
    void props.actions.holdRoute(name, { unit_ids, bonus_traits: [] });
  }
</script>

<template>
  <section class="board-area">
    <BoardTabs :boards="boards" :actions="actions" @focus-search="emit('focusSearch')" />
    <div class="board-row">
      <TraitColumn
        :tallies="view.tallies"
        :pinned="searched"
        @hover="(id) => emit('light', id)"
        @pin="(id) => emit('askTrait', id, plan.byTrait.get(id)?.count ?? 0)"
      />
      <div class="board-col">
        <BoardTools
          :plan="plan"
          :board="board"
          :breakdown="placed"
          :actions="actions"
          @snapshot="emit('snapshot')"
        />
        <HexBoard
          :index="index"
          :view="view"
          :tallies="standing"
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
        <BoardFooter
          v-model:under="under"
          :index="index"
          :plan="plan"
          :routes="routes"
          :finishes="finishes"
          :breakdown="placed"
          @adjust="adjustEmblem"
        />
        <FinishList
          v-if="under === 'finishes'"
          :index="index"
          :finishes="finishes"
          @show="(finish) => point(finish && { kind: 'finish', finish })"
          @hold="holdFinish"
        />
        <UnlockRoutes
          v-else-if="under === 'routes'"
          :index="index"
          :routes="routes"
          :style-at="styleAt"
          @show="(route) => point(route && { kind: 'route', route })"
          @hold="hold"
        />
        <BoardStats
          v-else-if="breakdown"
          :index="index"
          :plan="plan"
          :breakdown="breakdown"
          :actions="actions"
          :aria-busy="busy"
          :inert="busy"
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
