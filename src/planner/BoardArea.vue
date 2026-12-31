<script setup lang="ts">
  // The right side of the planner: the boards' tabs, then the traits of the one that's up beside it
  // and what it adds up to. Under it is what the ranked boards say of it, or, when asked, the routes to
  // Smeech or the boards to end on with Sona.
  import { computed, ref, shallowRef, toRef, watch } from 'vue';
  import { withJoining } from './board';
  import type { OpenBoard } from './boardTabs';
  import BoardFooter from './BoardFooter.vue';
  import BoardStats from './BoardStats.vue';
  import BoardTabs from './BoardTabs.vue';
  import BoardTools from './BoardTools.vue';
  import { useBreakdown } from './breakdown';
  import type { PlannerBridge } from './bridge';
  import type { CatalogIndex } from './catalog';
  import FinishList from './FinishList.vue';
  import HexBoard from './HexBoard.vue';
  import type { PlanView } from './planView';
  import { SMEECH, type Route } from './routes';
  import type { OverviewPack, Term } from './statsTypes';
  import { tallyTraits } from './tally';
  import TraitColumn from './TraitColumn.vue';
  import type { BoardSeen, CollabStatus, PlanUnit } from './types';
  import UnlockRoutes from './UnlockRoutes.vue';
  import { useFinishes, type FinishRow } from './useFinishes';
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

  /** The board being named, on its tab. */
  const naming = ref<string | null>(null);

  const searched = computed(() => props.terms.findLast((t) => t.kind === 'trait')?.id ?? null);
  const selected = computed(
    () => new Set(props.terms.flatMap((t) => (t.kind === 'unit' ? [t.id] : [])))
  );

  const routes = useRoutes({
    index: toRef(props, 'index'),
    plan: toRef(props, 'plan'),
    held: toRef(props, 'held'),
  });
  const finishes = useFinishes({
    index: toRef(props, 'index'),
    plan: toRef(props, 'plan'),
    collab: toRef(props, 'collab'),
    held: toRef(props, 'held'),
    bridge: props.bridge,
  });
  const { breakdown, busy } = useBreakdown({
    plan: toRef(props, 'plan'),
    pack: toRef(props, 'pack'),
    bridge: props.bridge,
  });
  const items = computed(
    () => new Map(breakdown.value?.units.map((u) => [u.unit_id, u.item_ids] as const))
  );
  // There's room for one list under the board.
  watch(routes.open, (on) => on && (finishes.open.value = false));
  watch(finishes.open, (on) => on && (routes.open.value = false));
  /** The row the pointer is on, in either list. */
  const pointed = shallowRef<Route | null>(null);
  const ending = shallowRef<FinishRow | null>(null);
  watch(
    [routes.open, finishes.open, finishes.available],
    () => (pointed.value = ending.value = null)
  );
  // The row under the pointer stays when its route is in the next answer too.
  watch(routes.found, (now) => {
    const team = pointed.value?.team.join();
    pointed.value = now?.find((r) => r.team.join() === team) ?? null;
  });

  /** That row, as the board shows it. */
  interface Shown {
    units: PlanUnit[];
    /** Where in `units` those who sit out are. */
    sits?: ReadonlySet<number>;
    joins?: ReadonlyMap<string, 'buy' | 'bench'>;
    /** The player's, on a board that isn't the plan's. */
    owned?: ReadonlyMap<string, number>;
    tallies: ReturnType<typeof tallyTraits>;
  }
  const shown = shallowRef<Shown | null>(null);
  /** Where the lit trait's units are on the board; null lights every one. */
  const highlight = computed(() => {
    // A route starts with the plan's own units; a board to end on has none of them.
    const tallies = shown.value?.owned ? shown.value.tallies : props.plan.tallies;
    const of = (id: string) => tallies.find((t) => t.trait.id === id)?.contributors;
    if (props.light) return of(props.light) ?? [];
    return (searched.value && of(searched.value)) || null;
  });
  watch([pointed, ending], async ([route, finish], _, onCleanup) => {
    let current = true;
    onCleanup(() => (current = false));
    const next = route ? await routeShown(route) : finish ? await finishShown(finish) : null;
    if (current) shown.value = next;
  });

  async function finishShown({ unit_ids }: FinishRow): Promise<Shown> {
    const [hexes] = await props.bridge.arrange([unit_ids]).catch(() => [[]]);
    const units = unit_ids.map((unit_id, i) => ({ unit_id, hex: hexes[i] ?? null }));
    return {
      units,
      owned: finishes.mine.value,
      tallies: tallyTraits(props.index, units, [], props.styleAt, props.held),
    };
  }

  async function routeShown(route: Route): Promise<Shown> {
    const { units, summons, bonus_traits } = props.plan;
    const joins = new Map([
      ...route.bench.map((id) => [id, 'bench'] as const),
      ...route.buys.map((b) => [b.id, 'buy'] as const),
    ]);
    // Without places the board shows only who sits out.
    const [hexes] = await props.bridge.arrange([[...joins.keys()]]).catch(() => [[]]);
    const joining = [...joins.keys()].map((unit_id, i) => ({ unit_id, hex: hexes[i] ?? null }));
    // Of a champion's copies, the last go first.
    const sits = new Set(units.flatMap((u, i) => (u.unit_id === SMEECH ? [i] : [])));
    for (const id of route.sits)
      sits.add(units.findLastIndex((u, i) => u.unit_id === id && !sits.has(i)));
    const team = route.team.map((unit_id) => ({ unit_id, hex: null }));
    return {
      units: withJoining(units, summons, joining),
      sits,
      joins,
      tallies: tallyTraits(props.index, team, bonus_traits, props.styleAt, props.held),
    };
  }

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
    <BoardTabs
      v-model:naming="naming"
      :boards="boards"
      :actions="actions"
      @focus-search="emit('focusSearch')"
    />
    <div class="board-row">
      <TraitColumn
        :tallies="shown?.tallies ?? plan.tallies"
        :pinned="searched"
        @hover="(id) => emit('light', id)"
        @pin="(id) => emit('askTrait', id, plan.byTrait.get(id)?.count ?? 0)"
      />
      <div class="board-col">
        <BoardTools
          :plan="plan"
          :board="board"
          :breakdown="breakdown"
          :actions="actions"
          @snapshot="emit('snapshot')"
        />
        <HexBoard
          :index="index"
          :units="shown?.units ?? plan.units"
          :summons="shown?.owned ? [] : plan.summons"
          :tallies="plan.tallies"
          :highlight="highlight"
          :selected="selected"
          :done="done"
          :items="shown ? undefined : items"
          :sits="shown?.sits"
          :joins="shown?.joins"
          :owned="shown?.owned"
          :fixed="!!shown"
          @place="(i, hex) => edit({ kind: 'place', index: i, hex })"
          @swap="(a, b) => edit({ kind: 'swap', a, b })"
          @place-summon="(i, hex) => edit({ kind: 'place_summon', index: i, hex })"
          @remove="(i) => edit({ kind: 'remove', index: i })"
          @select="(i) => emit('ask', plan.units[i].unit_id)"
          @resume="resume"
        />
        <BoardFooter
          :index="index"
          :plan="plan"
          :routes="routes"
          :finishes="finishes"
          :breakdown="breakdown"
          @adjust="adjustEmblem"
        />
        <FinishList
          v-if="finishes.open.value && finishes.available.value"
          :index="index"
          :finishes="finishes"
          @show="(finish) => (ending = finish)"
          @hold="holdFinish"
        />
        <UnlockRoutes
          v-else-if="routes.open.value && plan.teamSize"
          :index="index"
          :routes="routes"
          :style-at="styleAt"
          @show="(route) => (pointed = route)"
          @hold="hold"
        />
        <BoardStats
          v-else-if="breakdown"
          :index="index"
          :plan="plan"
          :breakdown="breakdown"
          :actions="actions"
          :aria-busy="busy"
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
