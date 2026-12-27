<script setup lang="ts">
  // One champion or item in a stats view or the hold picker: its art in a frame, in its cost's colour for a champion. A
  // champion opens its tooltip; an item says its name.
  import { computed } from 'vue';
  import Art from './Art.vue';
  import { costVar, type CatalogIndex } from './catalog';
  import { tips } from './tips';
  import { useIcons } from '../art';

  const props = defineProps<{
    index: CatalogIndex;
    id: string;
    /** A comp's carry: ringed in gold. */
    carry?: boolean;
  }>();
  const icons = useIcons();
  const unit = computed(() => props.index.unit(props.id));
  const item = computed(() => props.index.item(props.id));
  const name = computed(() => props.index.nameOf(props.id));
  const src = computed(() => {
    if (unit.value) return icons.unit(props.id, unit.value.icon);
    const icon = item.value?.icon ?? null;
    return item.value?.kind === 'emblem'
      ? icons.emblem(props.id, icon)
      : icons.item(props.id, icon);
  });
  function enter(e: PointerEvent) {
    if (unit.value) tips.enter({ kind: 'unit', id: props.id }, e.currentTarget as Element);
  }
</script>

<template>
  <span
    class="face"
    :class="{ carry }"
    :style="unit && { '--rim': costVar(unit.cost) }"
    :title="unit ? undefined : name"
    @pointerenter="enter"
    @pointerleave="unit && tips.leave()"
    ><Art :src="src" :label="name"
  /></span>
</template>

<style scoped>
  .face {
    display: block;
    flex: none;
    width: 28px;
    height: 28px;
    overflow: hidden;
    border: 1.5px solid var(--rim, var(--gold-dark));
    border-radius: var(--radius);
  }
  .carry {
    box-shadow: 0 0 0 1.5px var(--gold-bright);
  }
</style>
