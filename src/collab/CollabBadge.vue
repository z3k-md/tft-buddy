<script setup lang="ts">
  // The Collab badge: the trait's icon, and how boards at its first breakpoint placed with this
  // match's group. Mount it in a container the size src-tauri/src/collab_badge.rs makes its window.
  import { computed } from 'vue';
  import Average from '../planner/Average.vue';
  import TraitIcon from '../planner/TraitIcon.vue';
  import type { CollabBadge } from './types';

  const props = defineProps<{ badge: CollabBadge | null }>();
  const first = computed(() => props.badge?.steps[0]);
</script>

<template>
  <div class="area">
    <div v-if="badge" class="badge">
      <TraitIcon :id="badge.trait_id" class="icon" :icon="null" />
      <Average v-if="first" :of="first.average" />
    </div>
  </div>
</template>

<style scoped>
  .area {
    position: absolute;
    inset: 0;
    overflow: hidden;
    /* Sizes scale with the window, 46px tall on a 1440-tall game. */
    container-type: size;
    --u: calc(100cqh / 46);
  }

  .badge {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: calc(var(--u) * 8);
    background: rgba(12, 17, 24, 0.86);
    border: calc(var(--u) * 2) solid var(--gold-dark);
    font-size: calc(var(--u) * 22);
  }

  .badge:hover {
    border-color: var(--accent);
  }

  .icon {
    width: calc(var(--u) * 28);
    height: calc(var(--u) * 28);
    object-fit: contain;
  }
</style>
