<script setup lang="ts">
  // The plan strip's window. A click on a champion ticks it off, so the shop stops marking it, or
  // takes its tick back. A press that moves drags the strip, wherever it began, and the bottom-right
  // corner is a grip that resizes it. Rust sizes it to the plans and remembers where it was left and
  // how large (src-tauri/src/windows/strip.rs). It's never activated, so a press leaves TFT the keyboard.
  import { onMounted, shallowRef } from 'vue';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { useSubscriptions } from '../lifecycle';
  import { invoke } from '../perf';
  import {
    COMMANDS,
    EVENTS,
    type DoneArgs,
    type PlanStrip as Strip,
    type StripUnit,
  } from '../planner/contract/types';
  import { createPress } from '../press';
  import PlanStrip from './PlanStrip.vue';
  import { wanted } from './grip';

  const strip = shallowRef<Strip | null>(null);
  const keep = useSubscriptions();
  onMounted(() => void keep(listen<Strip>(EVENTS.strip, (e) => (strip.value = e.payload))));

  function tick(unit: StripUnit) {
    const args: DoneArgs = { unit_id: unit.unit_id, done: !unit.done };
    void invoke(COMMANDS.done, { args });
  }

  const press = createPress(
    (unit: StripUnit | null) => unit && tick(unit),
    () => void getCurrentWindow().startDragging()
  );

  function down(e: PointerEvent, unit: StripUnit | null) {
    // Held, so a quick drag is still heard once the pointer has left the strip.
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    press.down(e, unit);
  }

  function downOn(e: PointerEvent, unit: StripUnit) {
    e.stopPropagation();
    down(e, unit);
  }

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
  <div
    class="window"
    @pointerdown.left="down($event, null)"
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
