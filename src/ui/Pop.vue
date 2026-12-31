<script setup lang="ts">
  // A small control that opens what it's for under it: its label, then a panel that a click anywhere
  // else, or Esc, closes.
  import { onBeforeUnmount, ref, watch } from 'vue';

  defineProps<{ title?: string }>();
  const open = ref(false);
  const root = ref<HTMLElement | null>(null);
  const opener = ref<HTMLButtonElement | null>(null);

  /** The keyboard goes back to where it opened it from. */
  function close() {
    if (root.value?.contains(document.activeElement)) opener.value?.focus();
    open.value = false;
  }

  function away(e: PointerEvent) {
    if (!root.value?.contains(e.target as Node)) open.value = false;
  }
  function escape(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopImmediatePropagation();
    close();
  }
  function listen(on: boolean) {
    const change = on ? 'addEventListener' : 'removeEventListener';
    window[change]('pointerdown', away as EventListener, true);
    window[change]('keydown', escape as EventListener, true);
  }
  watch(open, listen);
  onBeforeUnmount(() => listen(false));
</script>

<template>
  <div ref="root" class="pop">
    <button ref="opener" class="pill" :title="title" :aria-expanded="open" @click="open = !open">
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
    background: #121923;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.55);
  }
</style>
