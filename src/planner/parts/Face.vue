<script setup lang="ts">
  // One champion or item in a stats view: its art in a frame, in its cost's colour for a champion.
  // Either opens its tooltip.
  import { computed } from 'vue';
  import Art from '../../ui/Art.vue';
  import type { CatalogIndex } from '../catalog';
  import { costVar } from '../../ui/colours';
  import { tips } from '../tips/tips';
  import { useIcons } from '../../art';

  const props = defineProps<{
    index: CatalogIndex;
    id: string;
    /** A comp's carry: ringed in gold. */
    carry?: boolean;
    /** An item's: the games counted by the number beside it. */
    games?: number;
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
  const tip = tips.on(() => {
    const { id, games } = props;
    if (unit.value) return { kind: 'unit', id };
    return item.value ? { kind: 'item', id, games } : null;
  });
</script>

<template>
  <span class="face" :class="{ carry }" :style="unit && { '--rim': costVar(unit.cost) }" v-on="tip"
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
