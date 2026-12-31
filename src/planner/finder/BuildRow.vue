<script setup lang="ts">
  // One of a champion's builds, and what it changes.
  import { THIN_COPIES } from '../../contract';
  import type { CatalogIndex } from '../catalog';
  import type { ListedBuild } from './itemList';
  import ItemRow from '../parts/ItemRow.vue';
  import { fmtCount, fmtDelta } from '../../ui/numbers';
  import { tone } from '../../ui/colours';

  defineProps<{
    index: CatalogIndex;
    build: ListedBuild;
    /** The items searched for. */
    own: readonly string[];
  }>();
</script>

<template>
  <div class="build" :class="{ thin: build.games < THIN_COPIES }">
    <ItemRow :index="index" :items="build.item_ids" :own="own" />
    <b :class="tone(build.delta)">{{ fmtDelta(build.delta) }}</b>
    <span class="games">{{ fmtCount(build.games) }} games</span>
  </div>
</template>

<style scoped>
  .build {
    display: flex;
    align-items: center;
    height: 38px;
    padding: 0 4px;
    border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
  }
  .thin {
    opacity: 0.6;
  }
  b {
    margin-left: auto;
  }
  .games {
    width: 92px;
    color: var(--muted);
    font-size: var(--fs-caption);
    text-align: right;
  }
</style>
