<script setup lang="ts">
  // The boards to end on with Sona, under the board (useFinishes.ts): who's on each, the match's
  // Collab champions ringed and the player's own underlined, and whom to play beside them until she's
  // unlocked. Pointing at one shows it on the board; Hold opens it as a board of its own, for the
  // shop to mark.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import Face from '../parts/Face.vue';
  import { fmtShare } from '../stats';
  import type { FinishList, FinishRow } from './useFinishes';

  const props = defineProps<{ index: CatalogIndex; finishes: FinishList }>();
  const emit = defineEmits<{
    /** The board the pointer is on. */
    show: [finish: FinishRow | null];
    hold: [finish: FinishRow];
  }>();
  const { sona, group, mine, found, rows } = props.finishes;

  const known = computed(() => group.value.length > 0);
  const name = computed(() => props.index.nameOf(sona.value ?? ''));
  const ring = computed(() => new Set(group.value));
</script>

<template>
  <section class="finishes" :aria-label="`Boards with ${name}`">
    <p v-if="found && !rows.length" class="note">No boards yet</p>
    <div v-if="rows.length" class="list">
      <span class="head">With {{ name }}</span>
      <span class="head">{{ known ? `Until ${name}` : 'Collab not known yet' }}</span>
      <span class="head num">Top 2</span><span class="head num">1st</span><span class="head" />
      <div
        v-for="row in rows"
        :key="row.unit_ids.join()"
        class="row"
        @pointerenter="emit('show', row)"
        @pointerleave="emit('show', null)"
        @focusin="emit('show', row)"
        @focusout="emit('show', null)"
      >
        <span class="faces">
          <Face
            v-for="id in row.team"
            :id="id"
            :key="id"
            :class="{ grouped: ring.has(id), mine: mine.has(id) }"
            :index="index"
          />
        </span>
        <span class="faces until">
          <template v-if="known && row.more">
            <span class="more">{{ row.more }} of</span>
            <Face
              v-for="id in row.from"
              :id="id"
              :key="id"
              :class="{ mine: mine.has(id) }"
              :index="index"
            />
          </template>
          <span v-else-if="known" class="more">–</span>
        </span>
        <b class="num">{{ fmtShare(row.top2) }}</b>
        <span class="num">{{ fmtShare(row.win) }}</span>
        <button
          class="hold"
          :aria-label="`Hold the board with ${row.team.map((id) => index.nameOf(id)).join(', ')}`"
          @click="emit('hold', row)"
        >
          Hold
        </button>
      </div>
    </div>
  </section>
</template>

<style scoped>
  .finishes {
    flex: 1;
    min-height: 0;
    margin-top: 6px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .list {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr) repeat(3, max-content);
    column-gap: 10px;
    row-gap: 4px;
  }
  .head {
    color: var(--muted);
    font-size: var(--fs-caption);
    line-height: 16px;
    white-space: nowrap;
  }
  .head:first-child {
    padding-left: 7px;
  }
  .row {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
    align-items: center;
    min-height: 40px;
    padding: 4px 6px;
    border: 1px solid var(--line);
    background: var(--raised);
  }
  .row:hover {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .faces {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  /* No tooltips here: they'd cover the row, and the board shows who's who. */
  .faces .face {
    width: 25px;
    height: 25px;
    pointer-events: none;
  }
  .until {
    flex-wrap: wrap;
  }
  .until .face {
    width: 22px;
    height: 22px;
  }
  .more {
    color: var(--muted);
    font-size: var(--fs-caption);
    white-space: nowrap;
  }
  .grouped {
    outline: 1.5px solid var(--coach);
  }
  .mine {
    box-shadow: 0 4px 0 -1px var(--picked);
  }
  .num {
    font-size: var(--fs-small);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .head.num {
    font-size: var(--fs-caption);
  }
  .note {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .hold {
    height: 28px;
    padding: 0 10px;
    border-color: var(--gold-dark);
    background: none;
    color: var(--accent);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .hold:hover {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }
</style>
