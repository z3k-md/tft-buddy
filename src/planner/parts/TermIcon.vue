<script setup lang="ts">
  // The picture of a term in the search box.
  import type { CatalogIndex } from '../catalog';
  import Face from './Face.vue';
  import type { Term } from '../contract/statsTypes';
  import TraitHex from './TraitHex.vue';

  defineProps<{
    index: CatalogIndex;
    term: Term;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
</script>

<template>
  <TraitHex
    v-if="term.kind === 'trait'"
    :id="term.id"
    :index="index"
    :count="term.count"
    :style-at="styleAt"
    icon
  />
  <Face v-else :id="term.id" :index="index" />
</template>
