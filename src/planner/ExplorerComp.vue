<script setup lang="ts">
  // A comp in Explorer: one line, whoever holds items bigger and first. It opens in place on its
  // board as the planner would stand it, who holds what, and the traits it has on.
  import { computed } from 'vue';
  import Average from './Average.vue';
  import { costVar, type CatalogIndex } from './catalog';
  import Delta from './Delta.vue';
  import Face from './Face.vue';
  import ItemRow from './ItemRow.vue';
  import { fmtCount } from './stats';
  import type { CompRow, Term } from './statsTypes';
  import { activeTraits, teamOf } from './terms';
  import TraitHex from './TraitHex.vue';
  import { BOARD_COLS, BOARD_ROWS, type Hex } from './types';
  import { CTRL } from '../platform';

  const props = defineProps<{
    index: CatalogIndex;
    row: CompRow;
    /** What its delta is against. */
    than: number | null;
    terms: readonly Term[];
    /** Where its team stands, in `teamOf` order. */
    hexes: readonly (Hex | null)[];
    open: boolean;
    /** The keyboard is on it. */
    marked: boolean;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{ toggle: []; copy: [] }>();

  const typed = computed(
    () => new Set(props.terms.flatMap((t) => (t.kind === 'unit' ? [t.id] : [])))
  );
  const items = computed(() => props.terms.flatMap((t) => (t.kind === 'item' ? [t.id] : [])));
  const traits = computed(() =>
    activeTraits(props.index, props.row, props.terms, props.styleAt).slice(0, 7)
  );
  const cells = computed(() => {
    const team = teamOf(props.row);
    return Array.from({ length: BOARD_ROWS * BOARD_COLS }, (_, at) => {
      const row = Math.floor(at / BOARD_COLS);
      const col = at % BOARD_COLS;
      const id = team[props.hexes.findIndex((h) => h?.row === row && h.col === col)];
      const cost = id && props.index.unit(id)?.cost;
      return {
        id,
        style: {
          left: `${((col + (row % 2) / 2) / (BOARD_COLS + 0.5)) * 100}%`,
          top: `${row * 23.08}%`,
          '--rim': cost ? costVar(cost) : undefined,
        },
      };
    });
  });
</script>

<template>
  <button class="row" :class="{ marked }" :aria-expanded="open" @click="emit('toggle')">
    <Average :of="row.average" />
    <Delta :of="row.average" :than="than" />
    <span class="comp">
      <TraitHex
        v-if="row.depth"
        :id="row.depth.trait_id"
        :index="index"
        :count="row.depth.count"
        :style-at="styleAt"
      />
      <span class="name">{{ row.name }}</span>
    </span>
    <span class="faces">
      <Face
        v-for="c in row.carriers"
        :id="c.unit_id"
        :key="c.unit_id"
        :index="index"
        class="main"
        :carry="typed.has(c.unit_id)"
      />
      <span class="rest">
        <Face v-for="id in row.unit_ids" :id="id" :key="id" :index="index" :carry="typed.has(id)" />
      </span>
    </span>
    <span class="muted">{{ fmtCount(row.boards) }}</span>
    <i class="chevron" aria-hidden="true" />
  </button>
  <div v-if="open" class="inside">
    <div class="hexes">
      <span
        v-for="(c, i) in cells"
        :key="i"
        class="cell"
        :class="{ full: c.id, typed: c.id && typed.has(c.id) }"
        :style="c.style"
      >
        <Face v-if="c.id" :id="c.id" :index="index" />
      </span>
    </div>
    <div class="info">
      <div class="holders">
        <span v-for="c in row.carriers" :key="c.unit_id" class="holder">
          <Face :id="c.unit_id" :index="index" :carry="typed.has(c.unit_id)" />
          <span class="name">{{ index.nameOf(c.unit_id) }}</span>
          <ItemRow :index="index" :items="c.item_ids" :own="items" />
        </span>
      </div>
      <div class="traits">
        <span v-for="t in traits" :key="t.id" class="trait">
          <TraitHex :id="t.id" :index="index" :count="t.count" :style-at="styleAt" />{{ t.name }}
        </span>
      </div>
      <div class="end">
        <span class="muted">{{
          row.reroll ? `Reroll ${index.nameOf(row.reroll)}` : `Level ${row.level}`
        }}</span>
        <button class="copy" :title="`${CTRL}+Enter`" @click="emit('copy')">Copy to planner</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
  .row {
    display: grid;
    grid-template-columns: 48px 48px 270px minmax(0, 1fr) 60px 14px;
    align-items: center;
    gap: 0 12px;
    width: calc(100% + 12px);
    height: 36px;
    margin: 0 -6px;
    padding: 0 6px;
    background: none;
    border: 0;
    border-top: 1px solid var(--line);
    text-align: left;
  }
  .row:hover,
  .row.marked {
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .row.marked {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .row[aria-expanded='true'] {
    background: color-mix(in srgb, var(--accent) 13%, transparent);
  }
  .average {
    font-size: 19px;
  }
  .average,
  .delta,
  .row > .muted {
    text-align: right;
  }
  .comp {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
  }
  .comp .hex {
    --s: 21px;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .faces {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .main {
    width: 29px;
    height: 29px;
  }
  .rest {
    display: flex;
    gap: 4px;
    min-width: 0;
    margin-left: 5px;
    padding: 2px;
  }
  .rest .face {
    flex: 0 1 23px;
    width: 23px;
    min-width: 8px;
    height: 23px;
  }
  .chevron {
    width: 7px;
    height: 7px;
    margin-left: 2px;
    border: solid var(--faint);
    border-width: 0 1.5px 1.5px 0;
    transform: translateY(-2px) rotate(45deg);
  }
  .row[aria-expanded='true'] .chevron {
    transform: translateY(2px) rotate(225deg);
  }
  .inside {
    display: flex;
    align-items: center;
    gap: 22px;
    margin: 0 -6px;
    padding: 10px 14px 11px;
    background: color-mix(in srgb, var(--accent) 5%, transparent);
  }
  .hexes {
    position: relative;
    flex: 0 0 266px;
    aspect-ratio: 7.5 / 3.7528;
  }
  .cell {
    position: absolute;
    width: 13.333%;
    height: 30.77%;
    padding: 1.5px;
  }
  /* The rim, then the art or the empty hex on top of it. */
  .cell::before,
  .cell::after {
    content: '';
    position: absolute;
    inset: 1.5px;
    clip-path: var(--hex-clip);
    background: var(--rim, #1f2732);
  }
  .cell::after {
    inset: 2.5px;
    background: linear-gradient(180deg, #121821, #0f141b);
  }
  .cell.full::after {
    display: none;
  }
  .cell .face {
    position: absolute;
    inset: 3.5px;
    width: auto;
    height: auto;
    border: 0;
    border-radius: 0;
    clip-path: var(--hex-clip);
  }
  .cell.typed::before {
    background: var(--gold-bright);
  }
  .cell.typed .face {
    inset: 5px;
  }
  .info {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 11px;
    min-width: 0;
  }
  .holders {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 7px 24px;
  }
  .holder {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
  }
  .holder .name {
    flex: 0 0 128px;
  }
  .traits {
    display: flex;
    flex-wrap: wrap;
    gap: 5px 14px;
  }
  .trait {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
    font-size: var(--fs-small);
    line-height: 1;
  }
  .trait .hex {
    --s: 20px;
  }
  .end {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .copy {
    margin-left: auto;
    padding: 4px 12px;
    background: none;
    border: 1px solid var(--gold-dark);
    color: var(--gold-bright);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .copy:hover {
    background: var(--accent-dim);
    border-color: var(--accent);
  }
</style>
