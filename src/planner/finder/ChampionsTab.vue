<script setup lang="ts">
  // The Champions tab: every champion, or with something searched a trait's own, who holds the
  // items, who carries, and who else those games had.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import ChampionLists from './ChampionLists.vue';
  import type { Finder } from './finder';
  import type { PlanView } from '../planView';
  import RosterGrid from './RosterGrid.vue';
  import SectionHead from '../../ui/SectionHead.vue';
  import type { Shown } from './shown';
  import { unitTerm } from '../terms';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    actions: PlanActions;
  }>();
  const { question, ranked, toggle } = props.finder;
  const { addUnit, removeCopy } = props.actions;

  const traits = computed(() =>
    question.value.flatMap((t) => (t.kind === 'trait' ? (props.index.trait(t.id) ?? []) : []))
  );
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
    <ChampionLists v-else :index="index" :plan="plan" :finder="finder" :actions="actions" />
  </div>
</template>

<style scoped>
  .members {
    padding-top: 6px;
  }
</style>
