<script setup lang="ts">
  // A padlock, marking a champion the game unlocks only once its condition is met. Sized by the
  // font: 1em square, in the current colour.
</script>

<template>
  <svg class="lock" viewBox="0 0 16 16" aria-hidden="true">
    <path class="shackle" d="M5 7.5V5a3 3 0 0 1 6 0v2.5" />
    <rect x="3" y="7.5" width="10" height="7" rx="1.6" />
  </svg>
</template>

<style scoped>
  .lock {
    flex: none;
    width: 1em;
    height: 1em;
    vertical-align: -0.125em;
    fill: currentColor;
  }
  .shackle {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
  }
</style>
