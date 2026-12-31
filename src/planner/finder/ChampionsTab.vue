<script setup lang="ts">
  // The Champions tab: every champion, or with something searched a trait's own, who holds the
  // items, who carries, and who else those games had.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import ChampionLists from './ChampionLists.vue';
  import type { Finder } from './finder';
  import type { PlanView } from '../planView';
  import RosterGrid from './RosterGrid.vue';
  import type { Shown } from './shown';
  import TraitMembers from './TraitMembers.vue';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    actions: PlanActions;
  }>();
  const { question, ranked } = props.finder;

  /** Nothing narrows them down: without the ranked games only a trait does. */
  const everyone = computed(() =>
    ranked.value ? !question.value.length : !question.value.some((t) => t.kind === 'trait')
  );
</script>

<template>
  <div>
    <TraitMembers v-bind="props" />
    <RosterGrid v-if="everyone" v-bind="props" />
    <ChampionLists v-else v-bind="props" />
  </div>
</template>
