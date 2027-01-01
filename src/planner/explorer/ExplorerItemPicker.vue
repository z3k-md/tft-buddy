<script setup lang="ts">
  // Every item one of Explorer's champions could hold, beside the box that was clicked: the ones they
  // hold most first.
  import { computed, onMounted, ref, watch } from 'vue';
  import { useAway } from '../../ui/away';
  import SectionHead from '../parts/SectionHead.vue';
  import { clientRect, cssZoom } from '../../ui/zoom';
  import type { CatalogIndex } from '../catalog';
  import type { Table } from '../../contract';
  import Face from '../parts/Face.vue';
  import { itemsFor } from './itemPicker';
  import { ITEM_LABELS } from './rows';

  const props = defineProps<{
    index: CatalogIndex;
    unitId: string;
    table: Table | null;
    opener: HTMLElement;
  }>();
  const emit = defineEmits<{ pick: [id: string]; close: [] }>();

  const sections = computed(() => itemsFor(props.index, props.table, props.unitId));

  const root = ref<HTMLElement | null>(null);
  useAway(
    () => [root.value, props.opener],
    () => true,
    () => emit('close')
  );
  const top = ref(0);
  /** Level with what was clicked, as far as there's room under it. */
  function place() {
    const el = root.value!;
    const within = el.offsetParent as HTMLElement;
    const from = (clientRect(props.opener).y - clientRect(within).y) / cssZoom(within);
    top.value = Math.max(0, Math.min(from - 12, within.clientHeight - el.offsetHeight - 8));
  }
  onMounted(place);
  // From one box to another by keyboard, it stays open.
  watch(() => props.opener, place, { flush: 'post' });
</script>

<template>
  <div
    ref="root"
    class="picker"
    role="dialog"
    :aria-label="`Item for ${index.nameOf(unitId)}`"
    :style="{ top: `${top}px` }"
  >
    <template v-for="{ kind, ids } in sections" :key="kind">
      <SectionHead :title="ITEM_LABELS[kind]" />
      <div class="grid">
        <button
          v-for="id in ids"
          :key="id"
          :aria-label="index.nameOf(id)"
          @click="emit('pick', id)"
        >
          <Face :id="id" :index="index" />
        </button>
      </div>
    </template>
  </div>
</template>

<style scoped>
  .picker {
    position: absolute;
    left: calc(100% - 4px);
    z-index: 16;
    width: 452px;
    max-height: calc(100% - 8px);
    padding: 8px 12px 12px;
    overflow-y: auto;
    border: 1px solid var(--gold-dark);
    background: var(--sheet);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.55);
    scrollbar-width: thin;
    scrollbar-color: var(--gold-dark) transparent;
  }
  .grid {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    padding-top: 7px;
  }
  button {
    padding: 0;
    border: 0;
    background: none;
  }
  .face {
    width: 30px;
    height: 30px;
  }
  button:is(:hover, :focus-visible) .face {
    border-color: var(--gold-bright);
  }
</style>
