<script setup lang="ts">
  // Something to click under Top, and what it changes.
  import { fmtDelta, tone } from '../stats';
  import { THIN_COPIES } from '../../contract';

  defineProps<{ delta: number; games: number }>();
</script>

<template>
  <button :class="{ thin: games < THIN_COPIES }">
    <slot />
    <b :class="tone(delta)">{{ fmtDelta(delta) }}</b>
  </button>
</template>

<style scoped>
  button {
    display: flex;
    align-items: center;
    gap: 6px;
    justify-content: center;
    height: 38px;
    padding: 0;
    background: var(--raised);
    border-color: var(--line);
  }
  .thin {
    opacity: 0.6;
  }
</style>
