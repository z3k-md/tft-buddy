<script setup lang="ts">
  // Dev builds' debug panel: a header that drags it and collapses it to itself, and what the
  // game-state reader knows. Clicks pass through all but the header. Rust shows, places and sizes
  // the window (src-tauri/src/windows/debug_panel.rs).
  import { computed, shallowRef } from 'vue';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import type { CollabStatus, StatePayload } from '../contract';
  import { useEvent } from '../lifecycle';
  import { invoke } from '../ipc';
  import { latest } from '../ui/latest';
  import { narrowed, round, view, type Narrowing } from './collab';
  import Readings from './Readings.vue';

  const payload = shallowRef<StatePayload | null>(null);
  void useEvent('gamestate://state', (p) => (payload.value = p));

  const names = shallowRef(new Map<string, string>());
  /** The id itself until the names are here. */
  const nameOf = (id: string) => names.value.get(id) ?? id;
  void invoke('planner_catalog').then(({ units, summons }) => {
    names.value = new Map([...units, ...summons].map(({ id, name }) => [id, name]));
  });

  let last: Narrowing | null = null;
  const status = shallowRef<CollabStatus | null>(null);
  const line = computed(() => view(status.value, last, nameOf));
  const collab = latest(
    () => invoke('planner_collab'),
    (now) => {
      const stage = payload.value?.state.stage.value;
      if (now) last = narrowed(last, now, stage ? round(stage) : null);
      status.value = now;
    }
  );
  void collab.loadAfter(useEvent('planner://collab', collab.accept));

  const collapsed = computed(() => payload.value?.collapsed ?? false);
  const drag = () => void getCurrentWindow().startDragging();
  const collapse = () => void invoke('debug_collapse', { on: !collapsed.value });
</script>

<template>
  <header :class="{ collapsed }" @pointerdown.left="drag">
    <h2>Debug</h2>
    <button
      :title="collapsed ? 'Expand' : 'Collapse'"
      :aria-label="collapsed ? 'Expand' : 'Collapse'"
      @pointerdown.stop
      @click="collapse"
    >
      {{ collapsed ? '+' : '−' }}
    </button>
  </header>
  <Readings v-if="payload && !collapsed" :payload="payload" :collab="line" :name-of="nameOf" />
</template>

<style scoped>
  /* The part that takes clicks: its height is HEADER in src-tauri/src/windows/debug_panel.rs. */
  header {
    position: absolute;
    inset: 0 0 auto;
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: 12px;
    border: 1px solid var(--gold-line);
    border-radius: var(--radius) var(--radius) 0 0;
    background: rgba(19, 25, 35, 0.95);
    cursor: move;
    user-select: none;
  }

  header.collapsed {
    border-radius: var(--radius);
  }

  h2 {
    margin: 0;
    color: var(--accent);
    font-size: var(--fs-micro);
    letter-spacing: 0.08em;
  }

  header button {
    width: 28px;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-title);
    line-height: 1;
    cursor: pointer;
  }

  header button:hover {
    color: var(--gold-bright);
  }
</style>
