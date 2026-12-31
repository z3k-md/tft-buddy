<script setup lang="ts">
  // Items as tiles, each with what it changes and, for no champion in particular, who holds it most.
  // With Ctrl held, a click is for the board, which only takes emblems.
  import { THIN_COPIES } from '../../contract';
  import type { CatalogIndex } from '../catalog';
  import Face from '../parts/Face.vue';
  import type { ListedItem } from './itemList';
  import { fmtDelta } from '../../ui/numbers';
  import { tone } from '../../ui/colours';

  defineProps<{
    index: CatalogIndex;
    rows: readonly ListedItem[];
    /** Something is known of the items: those with no number say so. */
    compares: boolean;
  }>();
  const emit = defineEmits<{
    pick: [id: string];
    /** Ctrl and a click. */
    put: [id: string];
    letGo: [id: string];
    /** The one the pointer came to; null once it's off them all. */
    hover: [id: string | null];
  }>();
</script>

<template>
  <div class="grid" @pointerleave="emit('hover', null)">
    <button
      v-for="r in rows"
      :key="r.id"
      class="item"
      :class="{ rare: compares && r.delta === null, thin: r.games < THIN_COPIES }"
      :aria-pressed="r.held > 0"
      :aria-label="index.nameOf(r.id)"
      @pointerenter="emit('hover', r.id)"
      @click="$event.ctrlKey || $event.metaKey ? emit('put', r.id) : emit('pick', r.id)"
      @contextmenu.prevent="emit('letGo', r.id)"
    >
      <Face :id="r.id" :index="index" :games="r.games" />
      <Face v-if="r.holder" :id="r.holder" :index="index" class="holder" />
      <span v-if="r.held > 1" class="copies">×{{ r.held }}</span>
      <b v-if="compares" :class="tone(r.delta)">{{ fmtDelta(r.delta) }}</b>
    </button>
  </div>
</template>

<style scoped>
  .grid {
    display: grid;
    grid-template-columns: repeat(9, minmax(0, 1fr));
    gap: 6px;
    padding: 8px 2px 2px;
  }
  .item {
    position: relative;
    display: grid;
    justify-items: center;
    gap: 2px;
    padding: 0;
    background: none;
    border: 0;
  }
  .item > .face:first-child {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
  }
  .item:hover > .face:first-child {
    border-color: var(--gold-bright);
  }
  .item[aria-pressed='true'] > .face:first-child {
    border-color: var(--picked);
    box-shadow: 0 0 0 1px var(--picked);
  }
  .item b {
    font-size: 12px;
    line-height: 16px;
  }
  .rare {
    opacity: 0.35;
  }
  .thin:not(.rare) b {
    opacity: 0.6;
  }
  .holder {
    position: absolute;
    top: -4px;
    right: -4px;
    width: 19px;
    height: 19px;
    border-width: 1px;
  }
  .copies {
    position: absolute;
    top: 0;
    left: 0;
    padding: 1px 3px;
    background: var(--picked);
    color: var(--picked-ink);
    font-size: 11px;
    font-weight: 800;
    line-height: 1.1;
  }
</style>
