<script setup lang="ts">
  // The Champions tab: every champion, or with something searched a trait's own, who holds the
  // items, who carries, and who else those games had.
  import { computed } from 'vue';
  import type { CatalogIndex } from './catalog';
  import ChampionRow from './ChampionRow.vue';
  import type { Finder } from './finder';
  import type { PlanView } from './planView';
  import RosterGrid from './RosterGrid.vue';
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
  }>();
  const { question, answer, ranked, toggle } = props.finder;
  const { addUnit, removeCopy } = props.actions;

  const traits = computed(() =>
    question.value.flatMap((t) => (t.kind === 'trait' ? (props.index.trait(t.id) ?? []) : []))
  );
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
      { title: 'Goes with', own: [], rows: units },
    ];
    return all.filter((l) => l.rows.length);
  });
  const steps = computed(() => nextSteps(props.plan.tallies));
  const ask = (id: string) => toggle(unitTerm(props.index, id));
</script>

<template>
  <div>
    <template v-for="t in traits" :key="t.id">
      <SectionHead :title="t.name" />
      <RosterGrid
        class="members"
        :index="index"
        :plan="plan"
        :units="index.membersOf(t.id)"
        @add="addUnit"
        @remove="removeCopy"
        @ask="ask"
      />
    </template>
    <RosterGrid
      v-if="!question.length || (!ranked && !traits.length)"
      :index="index"
      :plan="plan"
      @add="addUnit"
      @remove="removeCopy"
      @ask="ask"
    />
    <template v-else>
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
  </div>
</template>

<style scoped>
  .members {
    padding-top: 6px;
  }
</style>
