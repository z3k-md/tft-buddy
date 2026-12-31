<script setup lang="ts">
  // The Items tab: the components, the champion's best builds, every craftable item with what it
  // changes, or the artifacts or radiants known on it, and the emblems. An item clicked is one the
  // player holds; an emblem goes on the board.
  import { computed, toRef } from 'vue';
  import type { PlannerBridge } from '../contract/bridge';
  import type { CatalogIndex } from '../catalog';
  import BuildRow from './BuildRow.vue';
  import EmblemGrid from './EmblemGrid.vue';
  import Face from '../parts/Face.vue';
  import type { Finder } from './finder';
  import { useItemList } from './itemList';
  import ItemGrid from './ItemGrid.vue';
  import ItemKindSwitch from './ItemKindSwitch.vue';
  import { inComponentOrder } from './items';
  import type { PlanView } from '../planView';
  import SectionHead from '../../ui/SectionHead.vue';
  import type { Shown } from './shown';
  import type { OverviewPack } from '../contract/statsTypes';
  import { itemTerm } from '../terms';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    pack: OverviewPack | null;
    actions: PlanActions;
    bridge: PlannerBridge;
  }>();
  const emit = defineEmits<{ light: [traitId: string | null] }>();
  const { question, ranked, toggle, showItems } = props.finder;
  const { builds, items, kinds, kind, slams, known, held, pick, letGo } = useItemList({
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
      { title: 'Makes', rows: slams.value, kinds: [] },
      { title: 'Items', rows: items.value, kinds: kinds.value },
    ].filter((g) => g.rows.length)
  );
  /** Something is known of the items: those with no number say so. */
  const compares = computed(() => known.value.size > 0 || kind.value !== 'craftable');
  const search = (id: string) => toggle(itemTerm(props.index, id));
</script>

<template>
  <div>
    <template v-if="ranked">
      <SectionHead title="Components" />
      <div class="components">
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
      <BuildRow
        v-for="(r, i) in b.rows.slice(0, BUILDS)"
        :key="i"
        :index="index"
        :build="r"
        :own="searched"
      />
    </template>
    <template v-for="g in grids" :key="g.title">
      <SectionHead :title="g.title">
        <ItemKindSwitch v-if="g.kinds.length" :kinds="g.kinds" :kind="kind" @pick="showItems" />
      </SectionHead>
      <ItemGrid :index="index" :rows="g.rows" :compares="compares" @pick="pick" @let-go="letGo" />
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
  .components {
    display: grid;
    grid-template-columns: repeat(10, minmax(0, 1fr));
    gap: 6px;
    padding: 8px 2px 2px;
  }
  .item {
    position: relative;
    padding: 0;
    background: none;
    border: 0;
  }
  .item > .face {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
  }
  .item:hover > .face {
    border-color: var(--gold-bright);
  }
  .item[aria-pressed='true'] > .face {
    border-color: var(--picked);
    box-shadow: 0 0 0 1px var(--picked);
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
</style>
