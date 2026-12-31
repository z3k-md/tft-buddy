<script setup lang="ts">
  // The Items tab. For a champion, its best builds and what each item changes: one clicked is one
  // the player holds. Otherwise every item there is, a click opening Explorer on who it does most
  // for. An emblem also goes on the board, with Ctrl and a click, and comes off with a right-click.
  import { computed, toRef } from 'vue';
  import type { PlannerBridge } from '../bridge';
  import { ITEM_HEADINGS, type CatalogIndex } from '../catalog';
  import BuildRow from './BuildRow.vue';
  import type { Finder } from './finder';
  import { useItemList, type ListedItem } from './itemList';
  import ItemGrid from './ItemGrid.vue';
  import ItemKindSwitch from './ItemKindSwitch.vue';
  import type { PlanView } from '../planView';
  import SectionHead from '../../ui/SectionHead.vue';
  import type { Shown } from './shown';
  import type { Levels, OverviewPack, Term } from '../../contract';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    pack: OverviewPack | null;
    actions: PlanActions;
    bridge: PlannerBridge;
  }>();
  const emit = defineEmits<{
    light: [traitId: string | null];
    seek: [terms: Term[], levels: Levels | null];
  }>();
  const { question, ranked, showItems } = props.finder;
  const { builds, items, others, kinds, kind, slams, known, pick, letGo } = useItemList({
    index: () => props.index,
    pack: toRef(props, 'pack'),
    bridge: props.bridge,
    finder: props.finder,
    seek: (terms, levels) => emit('seek', terms, levels),
  });

  /** Of a champion's builds; its items are under them. */
  const BUILDS = 5;

  const searched = computed(() => question.value.flatMap((t) => (t.kind === 'item' ? [t.id] : [])));
  /** The set's emblems, lit when the board has them. One Riot has no art for (Hyperpop's) never
   * turns up in a game; "@" still finds it. */
  const emblems = computed(() =>
    props.index.emblems
      .filter((e) => e.item.icon)
      .map(({ item, trait }): ListedItem => ({
        id: item.id,
        delta: known.value.get(item.id)?.delta ?? null,
        games: known.value.get(item.id)?.games ?? 0,
        holder: null,
        held:
          props.plan.byTrait.get(trait.id)?.bonus ||
          searched.value.filter((id) => id === item.id).length,
      }))
  );
  const grids = computed(() =>
    [
      { title: 'Makes', rows: slams.value, kinds: [] },
      { title: 'Items', rows: items.value, kinds: kinds.value },
      // Nothing to look up without the ranked games.
      ...(ranked.value && others.value
        ? [
            { title: ITEM_HEADINGS.radiant, rows: others.value.radiants, kinds: [] },
            { title: ITEM_HEADINGS.artifact, rows: others.value.artifacts, kinds: [] },
          ]
        : []),
      { title: ITEM_HEADINGS.emblem, rows: emblems.value, kinds: [] },
    ].filter((g) => g.rows.length)
  );
  /** With levels picked and nothing searched, the numbers are of no question asked here. */
  const compares = (rows: readonly ListedItem[]) =>
    question.value.length > 0 && rows.some((r) => r.delta !== null);

  const traitOf = (id: string) => props.index.item(id)?.grants_trait ?? null;
  function put(id: string, add: boolean) {
    const trait = traitOf(id);
    if (trait) props.actions.adjustEmblem(trait, add);
    else if (add) pick(id);
    else letGo(id);
  }
  /** Without the ranked games an emblem has only the board to go to. */
  const click = (id: string) => (ranked.value ? pick(id) : put(id, true));
</script>

<template>
  <div>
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
      <ItemGrid
        :index="index"
        :rows="g.rows"
        :compares="compares(g.rows)"
        @pick="click"
        @put="(id) => put(id, true)"
        @let-go="(id) => put(id, false)"
        @hover="(id) => emit('light', id && traitOf(id))"
      />
    </template>
  </div>
</template>
