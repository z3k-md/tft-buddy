<script setup lang="ts">
  // The header's search box, with chips for what narrows it. Ctrl+Shift+S turns it into the field
  // for a copy's name. Explorer puts more in it (ExplorerBar.vue): before and after the text, and
  // under the box.
  import { ref } from 'vue';
  import NameField from './NameField.vue';
  import { looksLikeTeamCode } from './search';

  const text = defineModel<string>({ required: true });
  defineProps<{
    placeholder: string;
    /** "@" was typed: emblems are searched. */
    emblems: boolean;
    /** The pinned trait's name. */
    trait: string | null;
    /** The name suggested for a copy while its name is asked for. */
    naming: string | null;
    /** What completes the text, shown after it. */
    ghost?: string;
  }>();
  const emit = defineEmits<{
    unpin: [];
    /** A team code was pasted. */
    code: [code: string];
    /** Naming ended, with the name or without one. */
    named: [name: string | null];
  }>();

  const input = ref<HTMLInputElement | null>(null);
  function onPaste(e: ClipboardEvent) {
    const pasted = e.clipboardData?.getData('text') ?? '';
    if (!looksLikeTeamCode(pasted)) return;
    e.preventDefault();
    emit('code', pasted);
  }

  defineExpose({ input });
</script>

<template>
  <div class="search" :class="{ bonus: emblems }">
    <template v-if="naming !== null">
      <span class="search-label">Save as</span>
      <NameField
        class="search-input"
        :name="naming"
        @end="(typed, entered) => emit('named', (entered && typed?.trim()) || null)"
      />
      <span class="search-hint"><kbd>↵</kbd> save · <kbd>Esc</kbd> cancel</span>
    </template>
    <template v-else>
      <svg class="search-icon" viewBox="0 0 20 20" width="15" height="15" aria-hidden="true">
        <circle cx="8.5" cy="8.5" r="5.5" fill="none" stroke="currentColor" stroke-width="2" />
        <path d="m13 13 4 4" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
      </svg>
      <span v-if="emblems" class="mode-chip">Emblems</span>
      <slot name="before" />
      <span class="field">
        <span v-if="ghost" class="ghost" aria-hidden="true"
          ><i>{{ text }}</i
          >{{ ghost }}</span
        >
        <input
          ref="input"
          v-model="text"
          class="search-input"
          :placeholder="placeholder"
          spellcheck="false"
          autocomplete="off"
          @paste="onPaste"
        />
      </span>
      <button
        v-if="text"
        class="dismiss"
        title="Clear the search (Esc)"
        aria-label="Clear the search"
        @click="text = ''"
      >
        ×
      </button>
      <span v-if="trait" class="trait-chip">
        {{ trait }}
        <button
          class="dismiss"
          title="Show every champion (Esc)"
          aria-label="Clear the trait"
          @click="emit('unpin')"
        >
          ×
        </button>
      </span>
      <slot name="after" />
      <slot name="below" />
    </template>
  </div>
</template>

<style scoped>
  /* A hextech field: two corners cut, a dark-gold edge that brightens on focus. The clip would
     cut a CSS border off at the corners, so the edge is a 1px ring drawn along the cut. */
  .search {
    --edge: color-mix(in srgb, var(--gold-dark) 75%, transparent);
    position: relative;
    isolation: isolate;
    flex: 0 1 560px;
    display: flex;
    align-items: center;
    gap: 9px;
    height: 40px;
    min-width: 0;
    padding: 0 13px;
  }

  /* Behind, so that what hangs under the box isn't cut off with it. */
  .search::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    background: rgba(4, 7, 11, 0.55);
    clip-path: polygon(9px 0, 100% 0, 100% calc(100% - 9px), calc(100% - 9px) 100%, 0 100%, 0 9px);
  }

  /* The outline, then the same shape 1px in (a 45° cut moves √2 px along each edge). */
  .search::after {
    content: '';
    position: absolute;
    inset: 0;
    pointer-events: none;
    background: var(--edge);
    clip-path: polygon(
      evenodd,
      9px 0,
      100% 0,
      100% calc(100% - 9px),
      calc(100% - 9px) 100%,
      0 100%,
      0 9px,
      9px 0,
      9.41px 1px,
      calc(100% - 1px) 1px,
      calc(100% - 1px) calc(100% - 9.41px),
      calc(100% - 9.41px) calc(100% - 1px),
      1px calc(100% - 1px),
      1px 9.41px,
      9.41px 1px
    );
    transition: background 90ms;
  }

  .search:focus-within {
    --edge: var(--accent);
  }

  .search.bonus:focus-within {
    --edge: rgba(240, 184, 107, 0.8);
  }

  .search-icon {
    flex: none;
    color: var(--faint);
  }

  .search-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    outline: none;
    background: transparent;
    font-size: var(--fs-body);
    font-weight: 500;
    user-select: text;
  }

  .field {
    position: relative;
    display: flex;
    flex: 1 1 0;
    align-items: center;
    height: 100%;
    min-width: 70px;
  }

  .ghost {
    position: absolute;
    left: 0;
    right: 0;
    overflow: hidden;
    color: var(--faint);
    font-weight: 500;
    white-space: pre;
    pointer-events: none;
  }

  .ghost i {
    font-style: normal;
    visibility: hidden;
  }

  .search-input::placeholder {
    color: var(--faint);
    font-weight: 400;
  }

  .search-label {
    flex: none;
    padding: 1px 7px;
    border-radius: 2px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: var(--fs-caption);
    font-weight: 700;
  }

  .search-hint {
    flex: none;
    font-size: var(--fs-caption);
    color: var(--muted);
  }

  .mode-chip {
    flex: none;
    padding: 1px 6px;
    border-radius: 2px;
    background: rgba(240, 184, 107, 0.16);
    color: #f0b86b;
    font-size: var(--fs-caption);
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .trait-chip {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    padding: 0 2px 0 8px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    color: var(--accent);
    font-size: var(--fs-small);
    font-weight: 600;
  }

  .trait-chip .dismiss {
    color: inherit;
    opacity: 0.7;
  }

  .trait-chip .dismiss:hover {
    opacity: 1;
  }

  kbd {
    font-family: inherit;
    font-size: var(--fs-caption);
    font-weight: 600;
    padding: 0 4px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.07);
    color: var(--muted);
  }
</style>
