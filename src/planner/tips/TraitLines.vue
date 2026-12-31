<script setup lang="ts">
  // A champion's traits in a tooltip, a line each.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import type { CatalogUnit } from '../../contract';
  import TraitIcon from '../../ui/TraitIcon.vue';

  const props = defineProps<{ index: CatalogIndex; unit: CatalogUnit }>();
  const traits = computed(() => props.unit.traits.flatMap((id) => props.index.trait(id) ?? []));
</script>

<template>
  <span v-for="t in traits" :key="t.id" class="trait">
    <TraitIcon :id="t.id" :icon="t.icon" />{{ t.name }}
  </span>
</template>

<style scoped>
  .trait {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: #cfd6de;
  }

  .trait img {
    width: 14px;
    height: 14px;
  }
</style>
