<script setup lang="ts">
  // How games went by the final level they reached and, for a champion, its star: a level and a
  // star are each a click, and a cell is both. Without stars it's one row, the levels alone.
  import Average from './Average.vue';
  import { LEVELS } from '../rules/levels';
  import { fmtCount, fmtGames } from '../../ui/numbers';
  import { THIN_COPIES, type LevelCell, type LevelGrid } from '../../contract';
  import { tips } from '../tips/tips';

  /** A column's head. */
  export interface LevelHead {
    on: boolean;
    /** Beside its label. */
    note?: string;
    disabled?: boolean;
  }
  defineProps<{
    grid: LevelGrid;
    heads: readonly LevelHead[];
    /** Whether a cell is among what's picked. */
    lit?: (star: number, at: number) => boolean;
  }>();
  const emit = defineEmits<{
    level: [at: number];
    star: [star: number];
    cell: [star: number, at: number];
  }>();

  const thin = (cell: LevelCell) => cell.boards < THIN_COPIES;
  const stars = (n: number) => '★'.repeat(n);
</script>

<template>
  <div class="level-grid">
    <span class="corner">Final level</span>
    <button
      v-for="(head, at) in heads"
      :key="at"
      class="head"
      :class="{ thin: !grid.stars.length && thin(grid.all[at]) }"
      :aria-pressed="head.on"
      :aria-label="`Level ${LEVELS[at].label}`"
      v-on="tips.label(fmtGames(grid.all[at].boards))"
      :disabled="head.disabled"
      @click="emit('level', at)"
    >
      <span class="label">{{ LEVELS[at].label }}</span>
      <Average v-if="!grid.stars.length" :of="grid.all[at].average" />
      <span v-if="head.note" class="note">{{ head.note }}</span>
    </button>
    <template v-for="row in grid.stars" :key="row.star">
      <button class="star" :aria-label="`${row.star} star`" @click="emit('star', row.star)">
        {{ stars(row.star) }}<i>{{ stars(3 - row.star) }}</i>
      </button>
      <button
        v-for="(cell, at) in row.cells"
        :key="at"
        class="cell"
        :class="{ thin: thin(cell), lit: lit?.(row.star, at) }"
        v-on="tips.label(fmtGames(cell.boards))"
        @click="emit('cell', row.star, at)"
      >
        <Average :of="cell.average" />
        <span class="note">{{ fmtCount(cell.boards, true) }}</span>
      </button>
    </template>
  </div>
</template>

<style scoped>
  .level-grid {
    flex: none;
    display: grid;
    grid-template-columns: 74px repeat(4, minmax(0, 1fr));
    gap: 1px;
    border: 1px solid var(--line);
    background: var(--line);
    font-size: var(--fs-small);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .level-grid > * {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-width: 0;
    height: 29px;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: var(--well);
  }
  .corner {
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .level-grid > button:hover:not(:disabled) {
    background: var(--raised);
  }
  .label {
    color: var(--muted);
    font-weight: 700;
  }
  .note {
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .star {
    color: var(--gold-bright);
    font-size: 12px;
    letter-spacing: -1px;
  }
  .star i {
    color: var(--unlit);
    font-style: normal;
  }
  .average {
    font-size: 15px;
  }
  .thin > * {
    opacity: 0.5;
  }
  .level-grid > .lit,
  .level-grid > .head[aria-pressed='true'] {
    background: color-mix(in srgb, var(--accent) 20%, var(--well));
  }
  .head[aria-pressed='true'] .label {
    color: var(--gold-bright);
  }
  .head:disabled {
    opacity: 1;
    cursor: default;
  }
</style>
