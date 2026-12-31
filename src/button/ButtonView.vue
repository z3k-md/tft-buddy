<script setup lang="ts">
  // The floating TFT Buddy button over the game. Its window is never activated, so a click
  // leaves TFT the keyboard; Rust opens the panel. A press that moves turns into a window drag,
  // and Rust remembers where it was dropped. A right-click turns the shop marks off or on; a
  // red badge shows while they're off.
  import { invoke } from '../perf';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { computed, onMounted, ref } from 'vue';
  import { shopMarks, toggleMarks, watchStatus } from '../api';
  import { chordLabel } from '../chord';
  import { useSubscriptions } from '../lifecycle';
  import { COMMANDS } from '../planner/contract/types';
  import { createPress } from '../press';
  import BuddyHex from './BuddyHex.vue';

  const pressed = ref(false);
  const press = createPress<void>(
    () => void invoke(COMMANDS.toggle),
    () => void getCurrentWindow().startDragging(),
    () => (pressed.value = false)
  );

  // The chord and the marks as set, from the status: fetched at mount, then sent by Rust each
  // second.
  const hotkey = ref('');
  const marksOn = shopMarks.on;
  const title = computed(() => {
    const planner = hotkey.value ? `Team planner (${chordLabel(hotkey.value)})` : 'Team planner';
    return `${planner}\nRight-click: highlights ${marksOn.value ? 'off' : 'on'}`;
  });

  const keep = useSubscriptions();
  onMounted(() => {
    void keep(watchStatus((s) => (hotkey.value = s.hotkey)));
  });

  function down(e: PointerEvent) {
    press.down(e);
    pressed.value = true;
  }
</script>

<template>
  <button
    class="hex-button"
    :class="{ pressed }"
    :title="title"
    @pointerdown.left="down"
    @pointermove="press.move"
    @pointerup.left="press.up"
    @pointerleave="pressed = false"
    @pointercancel="press.cancel"
    @contextmenu.prevent="toggleMarks"
  >
    <BuddyHex />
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
