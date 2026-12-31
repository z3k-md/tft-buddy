<script setup lang="ts">
  // The portrait under the pointer while a champion is dragged from the roster (rosterDrag.ts):
  // a hex in its cost colour, dimmed where it wouldn't fit. The planner draws it inside itself,
  // so the panel's zoom and the planner's stacking apply.
  import { computed } from 'vue';
  import Art from '../../ui/Art.vue';
  import type { CatalogIndex } from '../catalog';
  import { costVar } from '../../ui/colours';
  import { rosterDrag } from './rosterDrag';
  import { useIcons } from '../../art';

  const props = defineProps<{ index: CatalogIndex }>();
  const icons = useIcons();

  const ghost = computed(() => {
    const r = rosterDrag.ghost.value;
    if (!r) return null;
    const unit = props.index.unit(r.unitId);
    if (!unit) return null;
    return {
      unit,
      src: icons.unit(unit.id, unit.icon),
      style: {
        transform: `translate(${r.left}px, ${r.top}px) translate(-50%, -50%) scale(1.04)`,
        '--c': costVar(unit.cost),
      },
    };
  });
</script>

<template>
  <div
    v-if="ghost"
    class="drag-ghost"
    :class="{ prismatic: ghost.unit.cost === 7 }"
    :style="ghost.style"
    aria-hidden="true"
  >
    <span class="dg-frame hex-frame">
      <span class="dg-face hex-face"><Art :src="ghost.src" :label="ghost.unit.name" /></span>
    </span>
  </div>
</template>

<style scoped>
  .drag-ghost {
    position: fixed;
    left: 0;
    top: 0;
    z-index: 50;
    width: 64px;
    height: 74px;
    /* Its own layer: following the pointer moves it without a layout or a redraw. */
    will-change: transform;
    pointer-events: none;
  }

  /* Its shadow, drawn once into its layer, as a unit lifted on the board has. */
  .drag-ghost::before {
    content: '';
    position: absolute;
    inset: 14% 10%;
    border-radius: 45%;
    box-shadow: 0 8px 16px 8px rgba(0, 0, 0, 0.6);
  }

  .dg-frame,
  .dg-face {
    position: absolute;
    clip-path: var(--hex-clip);
  }
</style>
