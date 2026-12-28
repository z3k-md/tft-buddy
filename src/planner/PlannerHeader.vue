<script setup lang="ts">
  // The planner's header: the way to the other screens, the search box (its slot), and whatever the
  // window that holds the planner adds. A press on its bare space drags that window. A storage
  // problem hangs under it as a banner, then stays as a chip while changes are off disk.
  import { computed, toRef } from 'vue';
  import Glyph from './Glyph.vue';
  import type { View } from './keys';
  import { useStorageNotice } from './notices';
  import type { PlanState } from './types';
  import { CTRL } from '../platform';

  const props = defineProps<{
    state: PlanState | null;
    view: View;
    /** A stats pack is loaded. */
    canExplore: boolean;
    /** Why the shop marks can't work. */
    marksNotice?: string | null;
  }>();
  const emit = defineEmits<{
    show: [view: View];
    close: [];
    drag: [];
    resetSpot: [];
  }>();

  const browsing = computed(() => props.view !== 'board');
  const { banner, dismiss, unsaved } = useStorageNotice(toRef(props, 'state'));

  function onDown(e: MouseEvent) {
    if (e.button !== 0 || (e.target as Element).closest('button, input, .search')) return;
    if (e.detail === 2) emit('resetSpot');
    else emit('drag');
  }
</script>

<template>
  <header class="head" @mousedown="onDown">
    <button
      class="tool screen"
      :disabled="!state"
      :title="browsing ? 'Back to board (Esc)' : `Comps (${CTRL}+K)`"
      @click="emit('show', browsing ? 'board' : 'comps')"
    >
      <Glyph :name="browsing ? 'back' : 'comps'" />
      <span>{{ browsing ? 'Back to board' : 'Comps' }}</span>
    </button>
    <button
      v-if="!browsing && canExplore && state"
      class="tool screen"
      :title="`The strongest comps for the items you have (${CTRL}+E)`"
      @click="emit('show', 'explorer')"
    >
      <Glyph name="explorer" />
      <span>Explorer</span>
    </button>
    <div v-if="browsing && state" class="active-comp">
      Active <b :title="state.active.name">{{ state.active.name }}</b>
    </div>
    <slot />
    <div class="head-actions">
      <span v-if="marksNotice" class="status-chip" :title="marksNotice">{{ marksNotice }}</span>
      <span v-if="unsaved" class="unsaved" :title="unsaved">not saved</span>
      <slot name="actions" />
      <button class="tool" title="Close (Esc)" aria-label="Close" @click="emit('close')">
        <Glyph name="close" />
      </button>
    </div>
  </header>

  <div v-if="banner" class="banner" role="status">
    <span class="banner-text" :title="banner">{{ banner }}</span>
    <button class="dismiss" title="Dismiss" aria-label="Dismiss" @click="dismiss">×</button>
  </div>
</template>

<style scoped>
  .head {
    grid-area: head;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 14px 0 16px;
    border-bottom: 1px solid var(--line);
    background: linear-gradient(180deg, rgba(40, 49, 64, 0.7), rgba(26, 33, 44, 0.4));
  }

  button.screen {
    width: auto;
    gap: 8px;
    padding: 0 16px;
    color: var(--gold-bright);
  }
  .active-comp {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: var(--fs-small);
    white-space: nowrap;
    min-width: 0;
  }
  .active-comp b {
    color: var(--text);
    max-width: 160px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Header buttons stand as tall as the search box. The slotted Settings button is the panel's. */
  .head :deep(button.tool) {
    height: 40px;
  }

  .head-actions :deep(button.tool) {
    width: 40px;
  }

  .head-actions :deep(button.tool svg) {
    width: 22px;
    height: 22px;
  }

  .head-actions {
    flex: none;
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .status-chip {
    max-width: 220px;
    padding: 3px 8px;
    border: 1px solid rgba(251, 191, 36, 0.35);
    border-radius: 2px;
    background: rgba(251, 191, 36, 0.1);
    color: var(--mid);
    font-size: var(--fs-caption);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .unsaved {
    font-size: var(--fs-caption);
    padding: 0 6px;
    border-radius: 2px;
    background: rgba(251, 191, 36, 0.13);
    color: var(--mid);
  }

  .banner {
    position: absolute;
    top: var(--head-h);
    left: 0;
    right: 0;
    z-index: 25;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 30px;
    padding: 0 12px 0 16px;
    border-bottom: 1px solid rgba(251, 191, 36, 0.3);
    background: #2a2210;
    color: #fcd98a;
    font-size: var(--fs-small);
  }

  .banner-text {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .banner .dismiss {
    color: inherit;
  }
</style>
