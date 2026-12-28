<script setup lang="ts">
  // The floating TFT Buddy button over the game. Its window is never activated, so a click
  // leaves TFT the keyboard; Rust opens the panel. A press that moves turns into a window drag,
  // and Rust remembers where it was dropped. A right-click turns the shop marks off or on; a
  // red badge shows while they're off.
  import { invoke } from '../perf';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { computed, onMounted, ref } from 'vue';
  import { shopMarks, watchStatus } from '../api';
  import { chordLabel } from '../chord';
  import { useSubscriptions } from '../lifecycle';
  import { COMMANDS } from '../planner/types';

  /** Pixels the pointer may move before a press becomes a drag. */
  const DRAG_AFTER = 4;
  let start: { x: number; y: number } | null = null;
  let dragging = false;
  const pressed = ref(false);

  // The chord and the marks as set, from the status: fetched at mount, then sent by Rust each
  // second.
  const hotkey = ref('');
  const marksOn = shopMarks.on;
  const title = computed(() => {
    const planner = hotkey.value ? `Team planner (${chordLabel(hotkey.value)})` : 'Team planner';
    return `${planner}\nRight-click: highlights ${marksOn.value ? 'off' : 'on'}`;
  });

  function toggleMarks() {
    shopMarks.set(!marksOn.value).catch(() => undefined);
  }
  const keep = useSubscriptions();
  onMounted(() => {
    void keep(watchStatus((s) => (hotkey.value = s.hotkey)));
  });

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    start = { x: e.screenX, y: e.screenY };
    dragging = false;
    pressed.value = true;
  }

  function move(e: PointerEvent) {
    if (!start || dragging) return;
    // Released outside the button: that press is over, and a later hover mustn't drag.
    if (!(e.buttons & 1)) return cancel();
    if (Math.hypot(e.screenX - start.x, e.screenY - start.y) >= DRAG_AFTER) {
      dragging = true;
      pressed.value = false;
      start = null;
      void getCurrentWindow().startDragging();
    }
  }

  function cancel() {
    start = null;
    pressed.value = false;
  }

  function up() {
    const click = start && !dragging;
    start = null;
    pressed.value = false;
    if (click) void invoke(COMMANDS.toggle);
  }
</script>

<template>
  <button
    class="hex-button"
    :class="{ pressed }"
    :title="title"
    @pointerdown="down"
    @pointermove="move"
    @pointerup="up"
    @pointerleave="pressed = false"
    @pointercancel="cancel"
    @contextmenu.prevent="toggleMarks"
  >
    <svg viewBox="0 0 512 512" aria-hidden="true">
      <!-- A hextech hex: a gold rim lit from the top left, a fine inner line, a cream lens. -->
      <defs>
        <linearGradient id="rim" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stop-color="#f0d590" />
          <stop offset="0.5" stop-color="#785a28" />
          <stop offset="1" stop-color="#c8aa6e" />
        </linearGradient>
        <linearGradient id="face" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#1d2531" />
          <stop offset="1" stop-color="#0e131b" />
        </linearGradient>
      </defs>
      <polygon
        points="256,40 443,148 443,364 256,472 69,364 69,148"
        fill="url(#face)"
        stroke="url(#rim)"
        stroke-width="34"
      />
      <polygon
        points="256,92 398,174 398,338 256,420 114,338 114,174"
        fill="none"
        stroke="#785a28"
        stroke-width="8"
      />
      <circle cx="236" cy="236" r="78" fill="none" stroke="#f0e6d2" stroke-width="30" />
      <line
        x1="294"
        y1="294"
        x2="350"
        y2="350"
        stroke="#f0e6d2"
        stroke-width="36"
        stroke-linecap="round"
      />
    </svg>
    <svg v-if="!marksOn" class="marks-off" viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="8" cy="8" r="7" fill="#f87171" stroke="#0f1720" stroke-width="1.5" />
      <path d="M4.5 11.5l7-7" stroke="#0f1720" stroke-width="2" stroke-linecap="round" />
    </svg>
  </button>
</template>

<style scoped>
  .hex-button {
    width: 100vw;
    height: 100vh;
    padding: 3px;
    border: 0;
    background: transparent;
    cursor: pointer;
    display: grid;
    place-items: center;
    transition:
      transform 90ms ease-out,
      filter 120ms ease-out;
    filter: drop-shadow(0 2px 4px rgba(0, 0, 0, 0.7));
    position: relative;
  }
  .hex-button svg {
    width: 100%;
    height: 100%;
  }
  /* Shop marks off: a red badge on the bottom-right corner. */
  .hex-button svg.marks-off {
    position: absolute;
    right: 2px;
    bottom: 2px;
    width: 38%;
    height: 38%;
  }
  .hex-button:hover {
    filter: drop-shadow(0 0 5px rgba(240, 213, 144, 0.55));
  }
  .hex-button.pressed {
    transform: scale(0.92);
  }
</style>
