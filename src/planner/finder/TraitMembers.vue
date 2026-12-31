<script setup lang="ts">
  // The champions of each trait searched for.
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
</script>

<template>
  <template v-for="t in question" :key="t.id">
    <template v-if="t.kind === 'trait'">
      <SectionHead :title="index.trait(t.id)?.name ?? t.id" />
      <RosterGrid class="members" v-bind="props" :units="index.membersOf(t.id)" />
    </template>
  </template>
</template>

<style scoped>
  .members {
    padding-top: 6px;
  }
</style>
