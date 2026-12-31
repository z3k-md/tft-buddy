<script setup lang="ts">
  // The champions of a search's games: who holds the items, who carries, and who else they had.
  import { computed } from 'vue';
  import type { CatalogIndex } from './catalog';
  import ChampionRow from './ChampionRow.vue';
  import type { Finder } from './finder';
  import type { PlanView } from './planView';
  import SectionHead from './SectionHead.vue';
  import type { Shown } from './shown';
  import type { ItemHolder, WithUnit } from './statsTypes';
  import { nextSteps } from './tally';
  import { unitTerm } from './terms';
  import type { PlanActions } from './usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    actions: PlanActions;
    /** Only the first few holders and carries. */
    brief?: boolean;
  }>();
  const { answer, toggle } = props.finder;
  const { addUnit, removeCopy } = props.actions;

  const BRIEF = 4;

  const explored = computed(() => answer.value?.explored);
  const lists = computed(() => {
    const { held = [], carries = [], units = [] } = explored.value ?? {};
    type Row = WithUnit & Partial<ItemHolder>;
    const all: { title: string; own: string[]; rows: Row[] }[] = [
      ...held.map((h) => ({
        title: held.length > 1 ? `${props.index.nameOf(h.item_id)} held by` : 'Held by',
        own: [h.item_id],
        rows: h.holders,
      })),
      { title: 'Carries', own: [], rows: carries },
      { title: 'Goes with', own: [], rows: props.brief ? [] : units },
    ];
    return all
      .map((l) => (props.brief ? { ...l, rows: l.rows.slice(0, BRIEF) } : l))
      .filter((l) => l.rows.length);
  });
  const steps = computed(() => nextSteps(props.plan.tallies));
  const ask = (id: string) => toggle(unitTerm(props.index, id));
</script>

<template>
  <template v-for="l in lists" :key="l.title">
    <SectionHead :title="l.title" />
    <ChampionRow
      v-for="r in l.rows"
      :id="r.unit_id"
      :key="r.unit_id"
      :index="index"
      :average="r.average"
      :than="explored!.average"
      :share="r.boards / Math.max(1, explored!.boards)"
      :on-board="plan.copies.has(r.unit_id)"
      :steps="steps"
      :items="r.item_ids"
      :own="l.own"
      @add="(hex) => addUnit(r.unit_id, hex)"
      @remove="removeCopy(r.unit_id)"
      @ask="ask(r.unit_id)"
    />
  </template>
</template>
