<script setup lang="ts">
  // Which of a champion's items are listed: the craftable ones, its artifacts or its radiants. Goes
  // in the list's heading.
  import { ITEM_HEADINGS } from '../catalog';
  import type { HeldKind } from './finder';

  defineProps<{ kinds: readonly { kind: HeldKind; none: boolean }[]; kind: HeldKind }>();
  const emit = defineEmits<{ pick: [kind: HeldKind] }>();
</script>

<template>
  <div class="kinds" role="radiogroup" aria-label="Items listed">
    <button
      v-for="k in kinds"
      :key="k.kind"
      role="radio"
      :aria-checked="k.kind === kind"
      :disabled="k.none"
      @click="emit('pick', k.kind)"
    >
      {{ ITEM_HEADINGS[k.kind] }}
    </button>
  </div>
</template>

<style scoped>
  .kinds {
    display: flex;
    flex: none;
    /* Beside the title, whatever else the heading has. */
    margin-right: auto;
    border: 1px solid var(--line);
  }
  button {
    height: 20px;
    padding: 0 9px;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 600;
    line-height: 1;
  }
  button:hover:not(:disabled) {
    color: var(--text);
  }
  button[aria-checked='true'] {
    background: var(--raised);
    color: var(--text);
  }
  button:disabled {
    opacity: 0.4;
  }
</style>
