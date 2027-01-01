<script setup lang="ts" generic="Row">
  // Boards to choose from, under the board: the one the pointer is on, or the keyboard, is shown in
  // the plan's place, and Hold opens it as a board of its own, for the shop to mark.
  defineProps<{
    rows: readonly Row[];
    keyOf: (row: Row) => string;
    /** What a row's Hold holds, for a screen reader. */
    labelOf: (row: Row) => string;
    /** These are for a board that has changed since: none can be held. */
    busy?: boolean;
  }>();
  const emit = defineEmits<{
    show: [row: Row | null];
    hold: [row: Row];
  }>();
  defineSlots<{
    /** A `.head` over each column. */
    heads(): unknown;
    /** The columns of a row, all but Hold. */
    default(props: { row: Row }): unknown;
  }>();
</script>

<template>
  <div class="list">
    <slot name="heads" />
    <span class="head" />
    <div
      v-for="row in rows"
      :key="keyOf(row)"
      class="row"
      @pointerenter="emit('show', row)"
      @pointerleave="emit('show', null)"
      @focusin="emit('show', row)"
      @focusout="emit('show', null)"
    >
      <slot :row="row" />
      <button
        class="hold"
        :disabled="busy"
        :aria-label="`Hold ${labelOf(row)}`"
        @click="emit('hold', row)"
      >
        Hold
      </button>
    </div>
  </div>
</template>

<style scoped>
  /* Its columns are the user's to set. */
  .list {
    display: grid;
    row-gap: 4px;
  }
  .head,
  :slotted(.head) {
    color: var(--muted);
    font-size: var(--fs-caption);
    line-height: 16px;
  }
  :slotted(.head:first-child) {
    padding-left: 7px;
  }
  .row {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
    align-items: center;
    min-height: 46px;
    padding: 4px 6px;
    border: 1px solid var(--line);
    background: var(--raised);
  }
  .row:hover {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .hold {
    height: 30px;
    padding: 0 12px;
    border-color: var(--gold-dark);
    background: none;
    color: var(--accent);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .hold:disabled {
    /* A press on it is the page's, which leaves the keyboard in the search. */
    pointer-events: none;
  }
  .hold:hover {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }
</style>
