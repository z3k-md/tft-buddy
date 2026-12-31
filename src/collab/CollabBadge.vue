<script setup lang="ts">
  // The Collab badge: the trait's icon, and how many of the boards that got late with this match's
  // group came first or second. Mount it in a container the size its window has
  // (src-tauri/src/windows/collab_badge.rs).
  import TraitIcon from '../ui/TraitIcon.vue';
  import { fmtShare } from '../planner/stats';
  import { top2, versus } from './shares';
  import type { CollabBadge } from '../contract';

  defineProps<{ badge: CollabBadge | null }>();
</script>

<template>
  <div class="area">
    <div v-if="badge" class="badge">
      <TraitIcon :id="badge.trait_id" class="icon" :icon="null" />
      <b v-if="badge.late" :class="versus(top2(badge.late.collab), top2(badge.late.others))">{{
        fmtShare(top2(badge.late.collab))
      }}</b>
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
    line-height: 1;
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
