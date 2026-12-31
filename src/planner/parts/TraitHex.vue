<script setup lang="ts">
  // A trait at one of its breakpoints: a hexagon in the game's colour for it, with the count on it
  // or, for `icon`, the trait's own.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import { styleVar } from '../../ui/colours';
  import { styleOf } from '../terms';
  import TraitIcon from '../../ui/TraitIcon.vue';

  const props = defineProps<{
    index: CatalogIndex;
    id: string;
    count: number;
    /** The game's colour for a trait at a count, where its text has one. */
    styleAt: (traitId: string, count: number) => number | null;
    icon?: boolean;
  }>();
  const trait = computed(() => props.index.trait(props.id));
  const colour = computed(() =>
    styleVar(styleOf(props.index, props.id, props.count, props.styleAt))
  );
</script>

<template>
  <span class="hex" :style="{ '--c': colour }" :title="`${count} ${trait?.name ?? id}`">
    <TraitIcon v-if="icon" :id="id" class="icon" :icon="trait?.icon ?? null" />
    <template v-else>{{ count }}</template>
  </span>
</template>

<style scoped>
  .hex {
    --s: 22px;
    display: grid;
    flex: none;
    place-items: center;
    width: var(--s);
    height: calc(var(--s) * 1.13);
    clip-path: var(--hex-clip);
    background: var(--c, var(--trait-2));
    color: #10151c;
    font-size: calc(var(--s) * 0.58);
    font-weight: 800;
    line-height: 1;
  }
  .icon {
    width: calc(var(--s) * 0.62);
    height: calc(var(--s) * 0.62);
    filter: brightness(0) opacity(0.85);
  }
</style>
