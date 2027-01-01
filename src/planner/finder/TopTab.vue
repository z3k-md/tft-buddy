<script setup lang="ts">
  // The Top tab, up while something is searched: the first few of what each of the others has on
  // it. What a champion would change on the player's board comes first, then the comps; then, by
  // what is searched, who holds what in the comp named, a trait's champions, what components make,
  // who holds an item, and a champion's items and emblems.
  import { computed, toRef } from 'vue';
  import type { PlannerBridge } from '../bridge';
  import BoardChanges from './BoardChanges.vue';
  import BuildRow from './BuildRow.vue';
  import type { CatalogIndex } from '../catalog';
  import ChampionEmblems from './ChampionEmblems.vue';
  import ChampionLists from './ChampionLists.vue';
  import { headingOf, type CompList } from './compList';
  import Face from '../parts/Face.vue';
  import type { Finder } from './finder';
  import ItemGrid from './ItemGrid.vue';
  import ItemKindSwitch from './ItemKindSwitch.vue';
  import { useItemList } from './itemList';
  import type { ListedComp } from './listedComp';
  import ItemRow from '../parts/ItemRow.vue';
  import type { PlanView } from '../planView';
  import RankedComp from './RankedComp.vue';
  import SavedComp from './SavedComp.vue';
  import SectionHead from '../../ui/SectionHead.vue';
  import type { Shown } from './shown';
  import type { FinderTab } from './tabs';
  import type { Levels, OverviewPack, StatsOverview, Term } from '../../contract';
  import { itemsOf, onlyUnit, unitsOf } from '../terms';
  import TraitMembers from './TraitMembers.vue';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    comps: Shown<CompList>;
    overview: StatsOverview | null;
    pack: OverviewPack | null;
    actions: PlanActions;
    bridge: PlannerBridge;
  }>();
  const emit = defineEmits<{
    /** The tab with the rest of a section. */
    go: [tab: FinderTab];
    open: [planId: string];
    openComp: [comp: ListedComp];
    light: [traitId: string | null];
    seek: [terms: Term[], levels: Levels | null];
  }>();
  const { question, hit, par, showItems } = props.finder;
  const { top, markedId } = props.comps;
  const { builds, items, kinds, kind, slams, known, pick, letGo } = useItemList({
    index: () => props.index,
    pack: toRef(props, 'pack'),
    bridge: props.bridge,
    finder: props.finder,
    sure: true,
    seek: (terms, levels) => emit('seek', terms, levels),
  });

  const BUILDS = 2;
  /** One row of them. */
  const ITEMS = 9;

  const units = computed(() => unitsOf(question.value).map((u) => u.id));
  const searched = computed(() => new Set(units.value));
  /** Who holds what in the comp named, once the search has it. */
  const team = computed(() => {
    const [comp] = top.value.comps;
    if (!comp || comp.key !== hit.value?.comp) return null;
    const holders = [...comp.items].filter(([, held]) => held.length);
    return holders.length ? { name: comp.name, holders } : null;
  });
  /** Each champion's builds, and for an only one the items that do most for it. Its artifacts and
   * radiants are there in place of them both. */
  const itemSections = computed(() => {
    const only = onlyUnit(question.value);
    const crafted = kind.value === 'completed';
    const best = items.value.slice(0, ITEMS);
    // The switch leaves little room for a name, and there's one champion.
    const plain = kinds.value.length || (question.value.length === 1 && !hit.value?.comp);
    return units.value
      .map((id) => ({
        id,
        title: plain ? 'Items' : `${props.index.nameOf(id)} items`,
        rows: builds.value.find((b) => crafted && b.unit_id === id)?.rows.slice(0, BUILDS) ?? [],
        best: only ? best : [],
        kinds: only ? kinds.value : [],
      }))
      .filter((u) => u.rows.length || u.best.length || u.kinds.length);
  });
  const held = computed(() => itemsOf(question.value));
</script>

<template>
  <div>
    <BoardChanges
      :index="index"
      :plan="plan"
      :finder="finder"
      :pack="pack"
      :actions="actions"
      :bridge="bridge"
    />
    <template v-if="top.saved.length || top.comps.length">
      <SectionHead :title="top.comps.length ? headingOf(index, top.without, 'Comps') : 'Saved'">
        <button
          v-if="top.total > top.saved.length + top.comps.length"
          class="all"
          @click="emit('go', 'comps')"
        >
          All {{ top.total }} ›
        </button>
      </SectionHead>
      <SavedComp
        v-for="p in top.saved"
        :key="p.id"
        :index="index"
        :board="p"
        :searched="searched"
        :in-plan="plan.copies"
        :active-id="plan.id"
        :aria-current="markedId === p.id"
        @open="emit('open', p.id)"
      />
      <RankedComp
        v-for="c in top.comps"
        :key="c.id"
        :index="index"
        :comp="c"
        sort="avg_place"
        :par="par"
        :searched="searched"
        :in-plan="plan.copies"
        :overview="overview"
        :aria-current="markedId === c.id"
        @open="emit('openComp', c)"
      />
    </template>
    <template v-if="team">
      <SectionHead :title="`${team.name} items`" />
      <div v-for="[id, on] in team.holders" :key="id" class="holder">
        <Face :id="id" :index="index" />
        <span class="name">{{ index.nameOf(id) }}</span>
        <ItemRow :index="index" :items="on" />
      </div>
    </template>
    <TraitMembers :index="index" :plan="plan" :finder="finder" :actions="actions" />
    <template v-if="slams.length">
      <SectionHead title="Makes" />
      <ItemGrid
        :index="index"
        :rows="slams"
        :compares="known.size > 0"
        @pick="pick"
        @put="pick"
        @let-go="letGo"
      />
    </template>
    <ChampionLists :index="index" :plan="plan" :finder="finder" :actions="actions" brief />
    <template v-for="u in itemSections" :key="u.id">
      <SectionHead :title="u.title">
        <ItemKindSwitch v-if="u.kinds.length" :kinds="u.kinds" :kind="kind" @pick="showItems" />
        <button class="all" @click="emit('go', 'items')">All ›</button>
      </SectionHead>
      <BuildRow v-for="(r, i) in u.rows" :key="i" :index="index" :build="r" :own="held" />
      <ItemGrid
        v-if="u.best.length"
        :index="index"
        :rows="u.best"
        compares
        @pick="pick"
        @put="pick"
        @let-go="letGo"
      />
    </template>
    <ChampionEmblems
      :index="index"
      :finder="finder"
      :pack="pack"
      :actions="actions"
      @light="(id) => emit('light', id)"
    />
  </div>
</template>

<style scoped>
  .all {
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 600;
  }
  .all:hover {
    color: var(--text);
  }
  .holder {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 38px;
    padding: 0 4px;
    border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: var(--fs-small);
    font-weight: 600;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
