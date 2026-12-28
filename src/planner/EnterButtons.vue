<script setup lang="ts">
  // What Enter and Ctrl+Enter do with the lit result, as buttons side by side: the filled one is
  // for the screen that's up, the other for the one across.
  import Glyph from './Glyph.vue';
  import { CTRL } from '../platform';

  export interface EnterAction {
    label: string;
    /** To the board, or to Explorer. */
    to: 'board' | 'explorer';
    /** The lit result can't go there. */
    disabled?: boolean;
  }

  defineProps<{ enter: EnterAction; across?: EnterAction | null }>();
  const emit = defineEmits<{ enter: []; across: [] }>();
</script>

<template>
  <div class="buttons">
    <button class="main" :title="enter.label" @click="emit('enter')">
      <Glyph :name="enter.to" /><span class="label">{{ enter.label }}</span
      ><kbd>↵</kbd>
    </button>
    <button v-if="across" :title="across.label" :disabled="across.disabled" @click="emit('across')">
      <Glyph :name="across.to" /><span class="label">{{ across.label }}</span
      ><kbd>{{ CTRL }}+↵</kbd>
    </button>
  </div>
</template>

<style scoped>
  .buttons {
    display: flex;
    gap: 8px;
    width: 100%;
  }
  button {
    display: flex;
    flex: 1 1 auto;
    align-items: center;
    justify-content: center;
    gap: 7px;
    min-width: 0;
    height: var(--ctl);
    padding: 0 9px;
    background: color-mix(in srgb, var(--accent) 8%, transparent);
    border: 1px solid var(--gold-dark);
    color: var(--gold-bright);
    font-size: var(--fs-small);
    font-weight: 600;
    white-space: nowrap;
  }
  button:hover:not(:disabled) {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    border-color: var(--accent);
  }
  .main,
  .main:hover:not(:disabled) {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  /* The other gives way first, but keeps room for "Explore". */
  .main {
    flex-shrink: 0;
    max-width: calc(100% - 158px);
  }
  .main:only-child {
    max-width: none;
  }
  .main:hover:not(:disabled) {
    filter: brightness(1.1);
  }
  svg {
    width: 15px;
    height: 15px;
  }
  .label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  kbd {
    flex: none;
    padding: 0 4px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.08);
    color: var(--muted);
    font-family: inherit;
    font-size: var(--fs-caption);
    font-weight: 600;
  }
  .main kbd {
    background: rgba(0, 0, 0, 0.18);
    color: inherit;
  }
</style>
