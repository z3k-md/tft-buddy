<script setup lang="ts">
  // The Items tab: the components, the champion's best builds, every craftable item with what it
  // changes, and the emblems. An item clicked is one the player holds; an emblem goes on the board.
  import { computed, toRef } from 'vue';
  import type { PlannerBridge } from './bridge';
  import type { CatalogIndex } from './catalog';
  import EmblemGrid from './EmblemGrid.vue';
  import Face from './Face.vue';
  import type { Finder } from './finder';
  import { useItemList } from './itemList';
  import ItemRow from './ItemRow.vue';
  import { inComponentOrder } from './items';
  import type { PlanView } from './planView';
  import SectionHead from './SectionHead.vue';
  import type { Shown } from './shown';
  import { fmtCount, fmtDelta, THIN, tone } from './stats';
  import type { OverviewPack } from './statsTypes';
  import { itemTerm } from './terms';
  import type { PlanActions } from './usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    pack: OverviewPack | null;
    actions: PlanActions;
    bridge: PlannerBridge;
  }>();
  const emit = defineEmits<{ light: [traitId: string | null] }>();
  const { question, ranked, toggle } = props.finder;
  const { builds, items, slams, known, held, pick, letGo } = useItemList({
    index: () => props.index,
    pack: toRef(props, 'pack'),
    bridge: props.bridge,
    finder: props.finder,
  });

  /** Of a champion's builds; its items are under them. */
  const BUILDS = 5;

  const components = computed(() => inComponentOrder(props.index.catalog.items));
  const searched = computed(() => question.value.flatMap((t) => (t.kind === 'item' ? [t.id] : [])));
  const grids = computed(() =>
    [
      { title: 'Makes', rows: slams.value },
      { title: 'Items', rows: items.value },
    ].filter((g) => g.rows.length)
  );
  /** Something is known of the items: those with no number say so. */
  const compares = computed(() => known.value.size > 0);
  const search = (id: string) => toggle(itemTerm(props.index, id));
</script>

<template>
  <div>
    <template v-if="ranked">
      <SectionHead title="Components" />
      <div class="grid components">
        <button
          v-for="c in components"
          :key="c.id"
          class="item"
          :aria-pressed="held(c.id) > 0"
          :aria-label="c.name"
          @click="search(c.id)"
          @contextmenu.prevent="letGo(c.id)"
        >
          <Face :id="c.id" :index="index" />
          <span v-if="held(c.id) > 1" class="copies">×{{ held(c.id) }}</span>
        </button>
      </div>
    </template>
    <template v-for="b in builds" :key="b.unit_id">
      <SectionHead :title="builds.length > 1 ? `${index.nameOf(b.unit_id)} builds` : 'Builds'" />
      <div
        v-for="(r, i) in b.rows.slice(0, BUILDS)"
        :key="i"
        class="build"
        :class="{ thin: r.games < THIN }"
      >
        <ItemRow :index="index" :items="r.item_ids" :own="searched" />
        <b :class="tone(r.delta ?? 0)">{{ r.delta === null ? '–' : fmtDelta(r.delta) }}</b>
        <span class="games">{{ fmtCount(r.games) }} games</span>
      </div>
    </template>
    <template v-for="g in grids" :key="g.title">
      <SectionHead :title="g.title" />
      <div class="grid">
        <button
          v-for="r in g.rows"
          :key="r.id"
          class="item"
          :class="{ rare: compares && r.delta === null, thin: r.games < THIN }"
          :aria-pressed="r.held > 0"
          :aria-label="index.nameOf(r.id)"
          :title="r.games ? `${index.nameOf(r.id)} · ${fmtCount(r.games)} games` : undefined"
          @click="pick(r.id)"
          @contextmenu.prevent="letGo(r.id)"
        >
          <Face :id="r.id" :index="index" />
          <Face v-if="r.holder" :id="r.holder" :index="index" class="holder" />
          <span v-if="r.held > 1" class="copies">×{{ r.held }}</span>
          <b v-if="compares" :class="tone(r.delta ?? 0)">{{
            r.delta === null ? '–' : fmtDelta(r.delta)
          }}</b>
        </button>
      </div>
    </template>
    <SectionHead title="Emblems" />
    <EmblemGrid
      :index="index"
      :by-trait="plan.byTrait"
      :known="known"
      :searchable="ranked"
      @hover="(id) => emit('light', id)"
      @adjust="actions.adjustEmblem"
      @search="search"
    />
  </div>
</template>

<style scoped>
  .grid {
    display: grid;
    grid-template-columns: repeat(9, minmax(0, 1fr));
    gap: 6px;
    padding: 8px 2px 2px;
  }
  .components {
    grid-template-columns: repeat(10, minmax(0, 1fr));
  }
  .item {
    position: relative;
    display: grid;
    justify-items: center;
    gap: 2px;
    padding: 0;
    background: none;
    border: 0;
  }
  .item > .face:first-child {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
  }
  .item:hover > .face:first-child {
    border-color: var(--gold-bright);
  }
  .item[aria-pressed='true'] > .face:first-child {
    border-color: var(--picked);
    box-shadow: 0 0 0 1px var(--picked);
  }
  .item b {
    font-size: 12px;
    line-height: 16px;
  }
  .rare {
    opacity: 0.35;
  }
  .thin:not(.rare) b,
  .build.thin {
    opacity: 0.6;
  }
  .holder {
    position: absolute;
    top: -4px;
    right: -4px;
    width: 19px;
    height: 19px;
    border-width: 1px;
  }
  .copies {
    position: absolute;
    top: 0;
    left: 0;
    padding: 1px 3px;
    background: var(--picked);
    color: var(--picked-ink);
    font-size: 11px;
    font-weight: 800;
    line-height: 1.1;
  }
  .build {
    display: flex;
    align-items: center;
    height: 38px;
    padding: 0 4px;
    border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
  }
  .build b {
    margin-left: auto;
  }
  .games {
    width: 92px;
    color: var(--muted);
    font-size: var(--fs-caption);
    text-align: right;
  }
</style>
