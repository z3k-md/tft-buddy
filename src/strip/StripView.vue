<script setup lang="ts">
  // The plan strip's window. A press anywhere on it drags it, and its bottom-right
  // corner is a grip that resizes it. Rust sizes it to the plans and remembers where it was left and
  // how large (src-tauri/src/strip.rs). It's never activated, so a press leaves TFT the keyboard.
  import { onMounted, shallowRef } from 'vue';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { useSubscriptions } from '../lifecycle';
  import { invoke } from '../perf';
  import { EVENTS, type PlanStrip as Strip } from '../planner/types';
  import PlanStrip from './PlanStrip.vue';
  import { wanted } from './grip';

  const strip = shallowRef<Strip | null>(null);
  const keep = useSubscriptions();
  onMounted(() => void keep(listen<Strip>(EVENTS.strip, (e) => (strip.value = e.payload))));

  const drag = () => void getCurrentWindow().startDragging();

  /** The pointer on screen (the window itself moves and grows) and the window's size, as the grip
   * was pressed; null while it isn't held. */
  let held: { x: number; y: number; w: number; h: number } | null = null;

  function grip(e: PointerEvent) {
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    held = { x: e.screenX, y: e.screenY, w: innerWidth, h: innerHeight };
    void invoke('strip_resize', { start: true, by: 1 });
  }

  function resize(e: PointerEvent) {
    if (!held) return;
    const by = wanted(held.w, held.h, e.screenX - held.x, e.screenY - held.y);
    void invoke('strip_resize', { start: false, by });
  }
</script>

<template>
  <div class="window" @pointerdown.left="drag">
    <PlanStrip :strip="strip" />
    <div
      class="grip"
      title="Resize"
      @pointerdown.left.stop="grip"
      @pointermove="resize"
      @lostpointercapture="held = null"
    />
  </div>
</template>

<style scoped>
  .window {
    position: absolute;
    inset: 0;
    cursor: move;
    user-select: none;
  }

  /* A fixed size, so it can be caught however small the strip is. */
  .grip {
    position: absolute;
    right: 0;
    bottom: 0;
    width: 16px;
    height: 16px;
    background: linear-gradient(135deg, transparent 50%, var(--accent) 50%);
    cursor: nwse-resize;
    touch-action: none;
  }

  .grip:hover,
  .grip:active {
    background: linear-gradient(135deg, transparent 50%, var(--gold-bright) 50%);
  }
</style>
