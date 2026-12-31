<script setup lang="ts">
  // The planner panel over the game. Rust shows it with the keyboard and sends
  // `planner://opened`; the planner focuses its search box then. Settings slide in over it
  // and close on a click anywhere else.
  // The page is laid out for DESIGN_H pixels of height and zoomed to the window, which Rust sizes
  // as a share of the game's (src-tauri/src/windows/panel.rs), so it looks the same over any game window.
  import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
  import Glyph from '../ui/Glyph.vue';
  import PlannerView from '../planner/PlannerView.vue';
  import HighlightsSwitch from './HighlightsSwitch.vue';
  import SampleMenu from './SampleMenu.vue';
  import SettingsView from './SettingsView.vue';
  import WelcomeCard from './WelcomeCard.vue';
  import { tauriBridge } from '../planner/bridge';
  import { useStats } from '../planner/stats';
  import { invoke } from '../perf';
  import { listen } from '../ipc';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import type { Sample, Status } from '../contract';
  import {
    getSettings,
    HAS_BACKEND,
    setSettings,
    shopMarks,
    watchStatus,
  } from '../api';
  import { chordRecording } from '../chord';
  import { useSubscriptions } from '../lifecycle';
  import { followClosed } from './closed';
  import { DESIGN_H } from './design';

  const bridge = tauriBridge();
  /** The stats pack, for the planner and Settings. */
  const stats = useStats(bridge);
  const settingsOpen = ref(false);
  /** The app's status, once a second: the planner says why the marks can't work, Settings the rest. */
  const status = ref<Status | null>(null);

  /** A new install, until its welcome has been read. */
  const welcome = ref(false);
  function welcomed() {
    welcome.value = false;
    getSettings()
      .then((s) => setSettings({ ...s, welcomed: true }))
      .catch(() => undefined);
  }

  /** Whose games are counted, for Explorer to change too: asked again after Settings might have. */
  const sample = ref<Sample | null>(null);
  function readSample() {
    if (!HAS_BACKEND) return;
    getSettings()
      .then((s) => (sample.value = s.server.sample))
      .catch(() => undefined);
  }
  watch(settingsOpen, (open) => open || readSample());
  function setSample(next: Sample) {
    sample.value = next;
    getSettings()
      .then((s) => setSettings({ ...s, server: { ...s.server, sample: next } }))
      .catch(() => undefined)
      .finally(readSample);
  }

  // The header drags the panel; Rust remembers where over the game it was left.
  function dragPanel() {
    if (HAS_BACKEND) void getCurrentWindow().startDragging();
  }
  function resetSpot() {
    if (HAS_BACKEND) void invoke('planner_reset_spot');
  }

  const viewport = ref({ w: window.innerWidth, h: window.innerHeight });
  const fit = computed(() => {
    const zoom = Math.max(0.5, viewport.value.h / DESIGN_H);
    return {
      zoom: String(zoom),
      width: `${viewport.value.w / zoom}px`,
      height: `${viewport.value.h / zoom}px`,
    };
  });
  function onResize() {
    viewport.value = { w: window.innerWidth, h: window.innerHeight };
  }

  // Esc closes the settings first; the planner's own Esc (close the panel) waits for the next one.
  // While Settings records a chord, Esc is the recorder's.
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && settingsOpen.value && !chordRecording.value) {
      e.stopImmediatePropagation();
      e.preventDefault();
      settingsOpen.value = false;
    }
  }
  /** Stops what never ends by itself while the panel is closed (styles.css). */
  function setClosed(closed: boolean) {
    document.documentElement.toggleAttribute('data-closed', closed);
  }
  const keep = useSubscriptions();
  onMounted(() => {
    if (HAS_BACKEND)
      void followClosed(bridge, keep, () => getCurrentWindow().isVisible(), setClosed);
    readSample();
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('resize', onResize);
    // Each opening starts at the planner, even if Settings were open when it last closed.
    void keep(bridge.onOpened(() => (settingsOpen.value = false)));
    void keep(bridge.onSnapshot(() => (settingsOpen.value = false)));
    void keep(watchStatus((s) => (status.value = s)));
    // The tray's Settings item opens the panel, then this (after `opened`).
    if (HAS_BACKEND) {
      void keep(listen('panel://settings', () => (settingsOpen.value = true)));
      getSettings()
        .then((s) => (welcome.value = !s.welcomed))
        .catch(() => undefined);
    }
  });
  onBeforeUnmount(() => {
    window.removeEventListener('keydown', onKey, true);
    window.removeEventListener('resize', onResize);
  });
</script>

<template>
  <div class="panel-root" :style="fit">
    <PlannerView
      :bridge="bridge"
      :stats="stats"
      :paused="settingsOpen || welcome"
      :highlights="shopMarks"
      :marks-notice="status?.notice"
      @drag="dragPanel"
      @reset-spot="resetSpot"
    >
      <template #sample>
        <SampleMenu v-if="sample" :sample="sample" @set="setSample" />
      </template>
      <template #actions>
        <HighlightsSwitch />
        <button
          class="tool"
          :class="{ on: settingsOpen }"
          title="Settings"
          @click="settingsOpen = !settingsOpen"
        >
          <Glyph name="settings" />
        </button>
      </template>
    </PlannerView>
    <Transition name="slide" :duration="160">
      <div v-if="settingsOpen" class="settings-layer">
        <div class="scrim" @click="settingsOpen = false" />
        <div class="drawer">
          <SettingsView
            :status="status"
            :stats="stats.overview.value"
            @close="settingsOpen = false"
          />
        </div>
      </div>
    </Transition>
    <WelcomeCard v-if="welcome" :hotkey="status?.hotkey ?? ''" @done="welcomed" />
  </div>
</template>

<style scoped>
  .panel-root {
    position: relative;
    overflow: hidden;
  }
  /* Settings, held inside the panel's frame (PlannerView's 2px edge and 3px gold band): nothing in
     it draws or scrolls over the gold. */
  .settings-layer {
    position: absolute;
    inset: 5px;
    z-index: 20;
    overflow: hidden;
  }
  .scrim {
    position: absolute;
    inset: 0;
    background: rgba(4, 9, 14, 0.45);
  }
  .drawer {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    box-shadow: -12px 0 32px rgba(0, 0, 0, 0.45);
  }
  .slide-enter-active .drawer,
  .slide-leave-active .drawer {
    transition: transform 0.16s ease;
  }
  .slide-enter-active .scrim,
  .slide-leave-active .scrim {
    transition: opacity 0.16s ease;
  }
  .slide-enter-from .drawer,
  .slide-leave-to .drawer {
    transform: translateX(100%);
  }
  .slide-enter-from .scrim,
  .slide-leave-to .scrim {
    opacity: 0;
  }
</style>
