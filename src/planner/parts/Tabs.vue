<script setup lang="ts" generic="T extends string">
  // The tabs over one of the planner's screens, the one that's up underlined. `--tab` is their height.
  defineProps<{ tabs: readonly T[]; labels: Readonly<Record<T, string>> }>();
  const up = defineModel<T>({ required: true });
</script>

<template>
  <nav class="tabs" role="tablist">
    <button v-for="t in tabs" :key="t" role="tab" :aria-selected="up === t" @click="up = t">
      {{ labels[t] }}
    </button>
  </nav>
</template>

<style scoped>
  .tabs button {
    height: var(--tab, var(--ctl-lg));
    /* The underline sits on the divider, not above it. */
    margin-bottom: -1px;
    padding: 0;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--muted);
    font-family: var(--display);
    font-size: var(--fs-small);
    font-weight: 700;
    letter-spacing: 0.06em;
    line-height: 1;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .tabs button:hover {
    color: var(--text);
  }
  .tabs button[aria-selected='true'] {
    color: var(--text);
    border-bottom-color: var(--accent);
  }
</style>
