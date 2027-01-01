<script setup lang="ts">
  // A small control that opens what it's for under it: its label, then a panel that a click anywhere
  // else, or Esc, closes.
  import { ref } from 'vue';
  import { useAway } from './away';

  /** What's set on it is its button's. */
  defineOptions({ inheritAttrs: false });
  const open = ref(false);
  const root = ref<HTMLElement | null>(null);
  const opener = ref<HTMLButtonElement | null>(null);

  /** The keyboard goes back to where it opened it from. */
  function close() {
    if (root.value?.contains(document.activeElement)) opener.value?.focus();
    open.value = false;
  }

  useAway(
    () => [root.value],
    () => open.value,
    (by) => (by === 'escape' ? close() : (open.value = false))
  );
</script>

<template>
  <div ref="root" class="pop">
    <button ref="opener" v-bind="$attrs" class="pill" :aria-expanded="open" @click="open = !open">
      <slot name="label" /><span class="more" aria-hidden="true">▾</span>
    </button>
    <div v-if="open" class="sheet"><slot :close="close" /></div>
  </div>
</template>

<style scoped>
  .pop {
    position: relative;
  }
  .more {
    margin-left: 6px;
    color: var(--faint);
    font-size: 11px;
  }
  .sheet {
    position: absolute;
    top: calc(100% + 5px);
    right: 0;
    z-index: 15;
    padding: 4px;
    border: 1px solid var(--gold-dark);
    background: var(--sheet);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.55);
  }
</style>
