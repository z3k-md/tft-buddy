<script setup lang="ts">
  // A build, the items typed ringed. Thief's Gloves fill the other slots with items nobody picks.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import { isThiefsGloves, MAX_HELD } from '../rules/items';
  import Face from './Face.vue';

  const props = defineProps<{
    index: CatalogIndex;
    items: readonly string[];
    own?: readonly string[];
  }>();
  const slots = computed(() => {
    const left = [...(props.own ?? [])];
    return props.items.map((id) => {
      const at = left.indexOf(id);
      if (at >= 0) left.splice(at, 1);
      return { id, own: at >= 0 };
    });
  });
  const random = computed(() =>
    props.items.length === 1 && isThiefsGloves(props.items[0]) ? MAX_HELD - 1 : 0
  );
</script>

<template>
  <span class="items">
    <Face v-for="(s, i) in slots" :id="s.id" :key="i" :index="index" :class="{ own: s.own }" />
    <span v-for="n in random" :key="`any${n}`" class="any">?</span>
  </span>
</template>

<style scoped>
  .items {
    --i: 27px;
    display: flex;
    flex: none;
    gap: 2px;
  }
  .face,
  .any {
    width: var(--i);
    height: var(--i);
  }
  .own {
    border-color: var(--gold-bright);
    box-shadow: 0 0 0 1px var(--gold-bright);
  }
  .any {
    display: grid;
    place-items: center;
    border: 1.5px dashed color-mix(in srgb, var(--accent) 35%, transparent);
    border-radius: var(--radius);
    color: var(--faint);
    font-size: 13px;
  }
</style>
