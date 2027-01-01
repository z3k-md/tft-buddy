<script setup lang="ts">
  import { tips } from '../tips/tips';
  // A count between a − and a +, each off at its end.
  withDefaults(defineProps<{ name: string; count: number; min?: number; max?: number }>(), {
    min: 0,
    max: Infinity,
  });
  const emit = defineEmits<{ adjust: [add: boolean] }>();
</script>

<template>
  <span class="counter" role="group" :aria-label="name">
    <button
      :disabled="count <= min"
      :aria-label="'Remove one ' + name"
      v-on="tips.label('Remove one ' + name)"
      @click="emit('adjust', false)"
    >
      −
    </button>
    <span aria-live="polite">{{ count }}</span>
    <button
      :disabled="count >= max"
      :aria-label="'Add one ' + name"
      v-on="tips.label('Add one ' + name)"
      @click="emit('adjust', true)"
    >
      +
    </button>
  </span>
</template>

<style scoped>
  .counter {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    color: var(--text);
    font-size: var(--fs-caption);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  button {
    display: grid;
    place-items: center;
    width: 21px;
    height: 21px;
    padding: 0;
    border: 0;
    border-radius: 2px;
    background: transparent;
    color: var(--accent);
    font-size: 16px;
    cursor: pointer;
  }

  button:enabled:hover {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    color: var(--text);
  }

  button:disabled {
    color: var(--faint);
    /* A press on it is the page's, which leaves the keyboard in the search. */
    pointer-events: none;
  }
</style>
