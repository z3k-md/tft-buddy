<script setup lang="ts">
  // A heading in the planner's lists, with whatever goes at its other end.
  defineProps<{ title: string }>();
</script>

<template>
  <div class="section-head">
    <h3>{{ title }}</h3>
    <slot />
  </div>
</template>

<style scoped>
  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    height: 30px;
    margin-top: 8px;
    border-bottom: 1px solid var(--line);
    font-size: var(--fs-caption);
    white-space: nowrap;
  }
  .section-head:first-child {
    margin-top: 0;
  }
  h3 {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    color: var(--accent);
    font-family: var(--display);
    font-size: 12.5px;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-overflow: ellipsis;
    text-transform: uppercase;
  }
</style>
