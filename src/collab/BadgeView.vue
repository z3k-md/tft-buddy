<script setup lang="ts">
  // The Collab badge's window. The pointer over it opens the card, which the overlay draws, and a
  // press drags it. Rust places it and remembers where it was left (src-tauri/src/windows/collab_badge.rs).
  // It's never activated, so a press leaves TFT the keyboard.
  import { onMounted, shallowRef } from 'vue';
  import { listen } from '../ipc';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { useSubscriptions } from '../lifecycle';
  import { invoke } from '../perf';
  import CollabBadge from './CollabBadge.vue';
  import type { CollabBadge as Badge } from '../contract';

  const badge = shallowRef<Badge | null>(null);
  const keep = useSubscriptions();
  onMounted(async () => {
    await keep(listen('collab://badge', (b) => (badge.value = b)));
    // One sent before this page loaded was missed.
    badge.value = await invoke('collab_badge');
  });

  const card = (on: boolean) => void invoke('collab_card', { on });
  function drag() {
    card(false);
    void getCurrentWindow().startDragging();
  }
</script>

<template>
  <div
    class="window"
    @pointerenter="card(true)"
    @pointerleave="card(false)"
    @pointerdown.left="drag"
  >
    <CollabBadge :badge="badge" />
  </div>
</template>

<style scoped>
  .window {
    position: absolute;
    inset: 0;
    cursor: move;
    user-select: none;
  }
</style>
