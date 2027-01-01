<script setup lang="ts">
  // The plan strip's window. A click on a champion ticks it off, so the shop stops marking it, or
  // takes its tick back. A press that moves drags the strip, wherever it began, and the bottom-right
  // corner is a grip that resizes it. Rust sizes it to the plans and remembers where it was left and
  // how large (src-tauri/src/windows/strip.rs). It's never activated, so a press leaves TFT the
  // keyboard.
  import { shallowRef } from 'vue';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { useEvent } from '../lifecycle';
  import { invoke } from '../ipc';
  import type { PlanStrip as Strip, StripUnit } from '../contract';
  import { createPress } from '../press';
  import PlanStrip from './PlanStrip.vue';
  import { wanted } from './grip';

  const strip = shallowRef<Strip | null>(null);
  /** The ticks sent since it was drawn: a second click takes the first one back. */
  const sent = new Map<string, boolean>();
  void useEvent('planner://strip', (s) => {
    strip.value = s;
    sent.clear();
  });

  function tick({ unit_id, done: drawn }: StripUnit) {
    const done = !(sent.get(unit_id) ?? drawn);
    sent.set(unit_id, done);
    void invoke('planner_set_done', { args: { unit_id, done } });
  }

  const press = createPress(
    (unit: StripUnit | null) => unit && tick(unit),
    () => void getCurrentWindow().startDragging()
  );

  function downOn(e: PointerEvent, unit: StripUnit) {
    e.stopPropagation();
    press.down(e, unit);
  }

  /** The pointer on screen (the window itself moves and grows) and the window's size, as the grip
   * was pressed; null while it isn't held. */
  let held: { x: number; y: number; w: number; h: number } | null = null;

  function grip(e: PointerEvent) {
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    held = { x: e.screenX, y: e.screenY, w: innerWidth, h: innerHeight };
    void invoke('strip_grip');
  }

  function resize(e: PointerEvent) {
    if (!held) return;
    const by = wanted(held.w, held.h, e.screenX - held.x, e.screenY - held.y);
    void invoke('strip_resize', { by });
  }
</script>

<template>
  <div
    class="window"
    @pointerdown.left="press.down($event, null)"
    @pointermove="press.move"
    @pointerup.left="press.up"
    @pointercancel="press.cancel"
  >
    <PlanStrip :strip="strip" @press="downOn" />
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
