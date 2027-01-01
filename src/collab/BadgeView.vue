<script setup lang="ts">
  // The Collab badge's window. The pointer over it opens the card, which the overlay draws, and a
  // press drags it. Rust places it and remembers where it was left
  // (src-tauri/src/windows/collab_badge.rs). It's never activated, so a press leaves TFT the keyboard.
  import { shallowRef } from 'vue';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { useEvent } from '../lifecycle';
  import { invoke } from '../ipc';
  import CollabBadge from './CollabBadge.vue';
  import { latest } from '../ui/latest';
  import type { CollabBadge as Badge } from '../contract';

  const badge = shallowRef<Badge | null>(null);
  const sent = latest(
    () => invoke('collab_badge'),
    (b) => (badge.value = b)
  );
  // One sent before this page loaded was missed.
  void useEvent('collab://badge', sent.accept).then(sent.load);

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
