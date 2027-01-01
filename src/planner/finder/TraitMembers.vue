<script setup lang="ts">
  // The champions of each trait searched for.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import type { Finder } from './finder';
  import type { PlanView } from '../planView';
  import RosterGrid from './RosterGrid.vue';
  import SectionHead from '../../ui/SectionHead.vue';
  import type { Shown } from './shown';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    actions: PlanActions;
  }>();
  const { question } = props.finder;
  const traits = computed(() => question.value.filter((t) => t.kind === 'trait'));
</script>

<template>
  <template v-for="t in traits" :key="t.id">
    <SectionHead :title="index.trait(t.id)?.name ?? t.id" />
    <RosterGrid class="members" v-bind="props" :units="index.membersOf(t.id)" />
  </template>
</template>

<style scoped>
  .members {
    padding-top: 6px;
  }
</style>
