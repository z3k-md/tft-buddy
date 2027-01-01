<script setup lang="ts">
  // The planner's header: the search box (its slot), and whatever the window that holds the planner
  // adds. A press on its bare space drags that window. A storage problem has a row under it, then
  // stays as a chip while changes are off disk.
  import { toRef } from 'vue';
  import Glyph from '../ui/Glyph.vue';
  import { useStorageNotice } from './notices';
  import type { PlanState } from '../contract';
  import { tips } from './tips/tips';

  const props = defineProps<{
    state: PlanState | null;
    /** Why the shop marks can't work. */
    marksNotice?: string | null;
  }>();
  const emit = defineEmits<{
    close: [];
    drag: [];
    resetSpot: [];
  }>();

  const { banner, dismiss, unsaved } = useStorageNotice(toRef(props, 'state'));

  function onDown(e: MouseEvent) {
    if (e.button !== 0 || (e.target as Element).closest('button, input, .search')) return;
    if (e.detail === 2) emit('resetSpot');
    else emit('drag');
  }
</script>

<template>
  <div class="top">
    <header class="head" @mousedown="onDown">
      <slot />
      <div class="head-actions">
        <span v-if="marksNotice" class="status-chip" v-on="tips.whole(marksNotice)">{{
          marksNotice
        }}</span>
        <span v-if="unsaved" class="unsaved" v-on="tips.label(unsaved)">not saved</span>
        <slot name="actions" />
        <button
          class="tool"
          v-on="tips.label('Close (Esc)')"
          aria-label="Close"
          @click="emit('close')"
        >
          <Glyph name="close" />
        </button>
      </div>
    </header>

    <div v-if="banner" class="banner" role="status">
      <span class="banner-text" v-on="tips.whole(banner)">{{ banner }}</span>
      <button class="dismiss" v-on="tips.label('Dismiss')" aria-label="Dismiss" @click="dismiss">
        ×
      </button>
    </div>
  </div>
</template>

<style scoped>
  .top {
    grid-area: head;
  }

  .head {
    display: flex;
    height: 60px;
    align-items: center;
    gap: 12px;
    padding: 0 14px 0 16px;
    border-bottom: 1px solid var(--line);
    background: linear-gradient(180deg, rgba(40, 49, 64, 0.7), rgba(26, 33, 44, 0.4));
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
    color: var(--warn);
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
    color: var(--warn);
  }

  .banner {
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
