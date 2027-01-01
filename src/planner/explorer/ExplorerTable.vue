<script setup lang="ts">
  // Explorer's rows, sorted by whichever heading was clicked last. Each can become a filter, be left
  // out, or go on the player's board; a comp opens as one. Who holds an item has columns of its own.
  import { computed } from 'vue';
  import Average from '../parts/Average.vue';
  import type { CatalogIndex } from '../catalog';
  import type { Explorer } from './explorer';
  import Face from '../parts/Face.vue';
  import type { PlanView } from '../planView';
  import { ADJUSTED, HOLDER_FACES, type Column, type ExplorerRow, type NumberColumn } from './rows';
  import { byCarries, pickLineup } from '../comps';
  import { fmtCount, fmtDelta, fmtShare } from '../../ui/numbers';
  import { tone } from '../../ui/colours';
  import type { OverviewPack } from '../../contract';
  import { tips } from '../tips/tips';
  import TraitHex from '../parts/TraitHex.vue';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    explorer: Explorer;
    /** How far the list is scrolled, in its own pixels. */
    scrolled: number;
    pack: OverviewPack | null;
    plan: PlanView;
    actions: PlanActions;
  }>();
  const emit = defineEmits<{
    /** A comp, by its key. */
    openComp: [key: string];
  }>();
  const { rows, tab, split, holding, sort, sortBy, on, held } = props.explorer;
  const { add, canAdd, giveTo, canGive } = props.explorer.filters;

  /** A row's height, in the page's pixels. */
  const ROW = 37;
  /** Champions star by star are hundreds of rows, slow to lay out: only those in sight are there,
   * with some to scroll to on either side. They change so many at a time. */
  const STEP = 10;
  const SHOWN = 5 * STEP;
  const first = computed(() => {
    const from = Math.floor(props.scrolled / ROW / STEP) * STEP - STEP;
    return Math.max(0, Math.min(from, rows.value.length - SHOWN));
  });
  const shown = computed(() =>
    rows.value.slice(first.value, first.value + SHOWN).map((row) => ({ row, put: placing(row) }))
  );
  const after = computed(() => rows.value.length - first.value - shown.value.length);

  const NAMES = { champions: 'Champion', items: 'Item', traits: 'Trait', comps: 'Comp' } as const;
  const heading = computed(() => {
    if (holding.value) return 'Champion';
    if (tab.value === 'champions' && !split.value) return 'Champion · 2★';
    // A longer list of them says whose items these are itself.
    const whose = tab.value === 'items' && held.value.length <= HOLDER_FACES ? on.value : null;
    return whose ? `Item on ${props.index.nameOf(whose)}` : NAMES[tab.value];
  });
  interface Heading {
    by: NumberColumn;
    label: string;
    title: string;
  }
  const COLUMNS: Heading[] = [
    { by: 'boards', label: 'Games', title: 'Ranked games with it' },
    { by: 'play', label: 'Play rate', title: 'Share of these games' },
    { by: 'average', label: 'Avg', title: 'How they really placed · Lower is better' },
    { by: 'top4', label: 'Top 4', title: 'Share of games placing 1st to 4th' },
    { by: 'win', label: 'Win', title: 'Share of games placing 1st' },
    { by: 'adjusted', label: 'Adjusted', title: ADJUSTED },
    {
      by: 'delta',
      label: 'Delta',
      title: 'Adjusted, against that of all these games · Lower is better',
    },
  ];
  const HOLDING: Heading[] = [
    { by: 'boards', label: 'Games', title: 'Finished builds holding it' },
    { by: 'play', label: 'Held', title: 'Share of their finished builds' },
    { by: 'adjusted', label: 'Avg with', title: `Holding it · ${ADJUSTED}` },
    { by: 'averageWithout', label: 'Avg without', title: `Their other builds · ${ADJUSTED}` },
    { by: 'delta', label: 'Delta', title: 'With it, against without · Lower is better' },
  ];
  const columns = computed(() => (holding.value ? HOLDING : COLUMNS));
  /** What stands between the name and the numbers. */
  const between = computed(() => {
    if (tab.value === 'comps') return 'Board';
    return tab.value === 'items' && !on.value ? 'Usual holder' : null;
  });
  /** Whether any row can go on the board. */
  const placeable = computed(
    () =>
      tab.value === 'champions' ||
      (tab.value === 'items' && rows.value.some((r) => props.index.item(r.id)?.grants_trait))
  );
  function order(by: Column) {
    if (sort.value.by !== by) return { arrow: '' };
    return sort.value.up
      ? { arrow: '↑', aria: 'ascending' as const }
      : { arrow: '↓', aria: 'descending' as const };
  }

  const FACES = 6;
  function team(key: string): string[] {
    const comp = props.pack?.comps.find((c) => c.key === key);
    const lineup = comp && pickLineup(comp);
    return lineup ? byCarries(props.index, lineup.unit_ids, comp.carries).slice(0, FACES) : [];
  }

  /** What a row puts on the board; null when it's nothing that goes there. */
  function placing(row: ExplorerRow) {
    if (row.kind === 'holder' || (row.kind === 'term' && row.term.kind === 'unit')) {
      const there = props.plan.copies.has(row.id);
      const { addUnit, removeCopy } = props.actions;
      return { there, toggle: () => (there ? removeCopy(row.id) : addUnit(row.id)) };
    }
    const trait = props.index.item(row.id)?.grants_trait;
    if (!trait) return null;
    return { there: false, toggle: () => props.actions.adjustEmblem(trait, true) };
  }
</script>

<template>
  <table :class="tab" :aria-rowcount="rows.length + 1">
    <thead>
      <tr>
        <th class="name" :aria-sort="order('name').aria">
          <button @click="sortBy('name')">{{ heading }} {{ order('name').arrow }}</button>
        </th>
        <th v-if="between" class="between">{{ between }}</th>
        <th v-for="c in columns" :key="c.by" :aria-sort="order(c.by).aria">
          <button :aria-description="c.title" v-on="tips.label(c.title)" @click="sortBy(c.by)">
            {{ order(c.by).arrow }} {{ c.label }}
          </button>
        </th>
        <th class="does">
          <div v-if="tab !== 'comps'">
            <span class="filter">Filter</span><span v-if="placeable" class="put">Board</span>
          </div>
        </th>
      </tr>
    </thead>
    <tbody>
      <tr v-if="first" aria-hidden="true" :style="{ height: `${first * ROW}px` }" />
      <tr v-for="({ row, put }, i) in shown" :key="row.key" :aria-rowindex="first + i + 2">
        <td class="name">
          <div>
            <TraitHex
              v-if="row.kind === 'term' && row.term.kind === 'trait'"
              :id="row.id"
              :index="index"
              :count="row.term.count"
              icon
            />
            <Face v-else-if="row.kind !== 'comp'" :id="row.id" :index="index" />
            <span
              class="text"
              v-on="
                row.kind === 'comp' && !row.id
                  ? tips.label('Boards of no known comp')
                  : tips.whole(row.name)
              "
              >{{ row.name }}</span
            >
            <span v-if="split && row.kind === 'term' && row.term.kind === 'unit'" class="star">{{
              '★'.repeat(row.term.star)
            }}</span>
          </div>
        </td>
        <td v-if="between" class="between">
          <div>
            <template v-if="row.kind === 'comp'">
              <Face v-for="id in team(row.id)" :id="id" :key="id" :index="index" />
            </template>
            <Face v-else-if="row.kind === 'term' && row.holder" :id="row.holder" :index="index" />
          </div>
        </td>
        <td class="muted">{{ fmtCount(row.boards) }}</td>
        <td>{{ fmtShare(row.play) }}</td>
        <template v-if="row.kind !== 'holder'">
          <td><Average :of="row.average" /></td>
          <td>{{ fmtShare(row.top4) }}</td>
          <td>{{ fmtShare(row.win) }}</td>
        </template>
        <td><Average :of="row.adjusted" /></td>
        <td v-if="row.kind === 'holder'"><Average :of="row.averageWithout" /></td>
        <td>
          <b v-if="row.delta !== null" :class="tone(row.delta)">{{ fmtDelta(row.delta) }}</b>
        </td>
        <td class="does">
          <div v-if="row.kind !== 'comp'">
            <button
              v-if="row.kind === 'holder'"
              :disabled="!canGive(row.id)"
              v-on="tips.label('Only games with it on them')"
              @click="giveTo(row.id)"
            >
              With
            </button>
            <template v-else>
              <button
                :disabled="!canAdd(row.term)"
                v-on="tips.label('Only games with it')"
                @click="add(row.term)"
              >
                With
              </button>
              <button
                v-if="row.out"
                class="no"
                :disabled="!canAdd(row.out, true)"
                v-on="tips.label('Only games without it')"
                @click="add(row.out, true)"
              >
                Without
              </button>
            </template>
            <button
              v-if="put"
              class="put"
              :class="{ there: put.there }"
              v-on="tips.label(put.there ? 'Take off your board' : 'Add to your board')"
              :aria-label="put.there ? 'Take off your board' : 'Add to your board'"
              @click="put.toggle"
            >
              {{ put.there ? '✓' : '＋' }}
            </button>
            <span v-else-if="placeable" class="put" />
          </div>
          <div v-else>
            <button
              v-if="row.id"
              v-on="tips.label('Open it as a board')"
              @click="emit('openComp', row.id)"
            >
              Open
            </button>
          </div>
        </td>
      </tr>
      <tr v-if="after" aria-hidden="true" :style="{ height: `${after * ROW}px` }" />
    </tbody>
  </table>
</template>

<style scoped>
  table {
    width: 100%;
    border-spacing: 0;
    font-size: var(--fs-small);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  th {
    position: sticky;
    /* Zooming would leave a sliver of a row showing over it. */
    top: -1px;
    z-index: 2;
    height: 32px;
    padding: 0;
    background: #111821;
    box-shadow: inset 0 -1px 0 var(--line);
    text-align: right;
  }
  th,
  th button {
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 600;
  }
  th button {
    height: 100%;
    padding: 0 8px;
    border: 0;
    background: none;
  }
  th button:hover {
    color: var(--text);
  }
  th[aria-sort] button {
    color: var(--gold-bright);
  }
  td {
    height: v-bind('`${ROW}px`');
    padding: 0 8px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.045);
    text-align: right;
  }
  tbody tr:is(:hover, :focus-within) {
    background: var(--hover);
  }
  th.name,
  td.name,
  .between {
    text-align: left;
  }
  th.between {
    padding: 0 8px;
  }
  td.name {
    width: 100%;
    max-width: 0;
    padding-left: 6px;
  }
  th.name button {
    padding-left: 6px;
  }
  td > div {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .items .between > div {
    justify-content: center;
  }
  .between > div {
    gap: 3px;
  }
  .text {
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
  }
  /* Comps with the same trait and carry differ only at the end. */
  .comps .text,
  .items .text {
    line-height: 16px;
    white-space: normal;
  }
  .star {
    color: var(--gold-bright);
    font-size: 12px;
    letter-spacing: -1px;
  }
  .hex {
    --s: 23px;
    margin: 0 2px;
  }
  .between .face {
    width: 25px;
    height: 25px;
  }
  .average {
    font-size: 15px;
  }
  .does {
    padding-right: 4px;
  }
  .does > div {
    display: flex;
    justify-content: flex-end;
    gap: 2px;
  }
  .does span {
    text-align: center;
  }
  .filter {
    flex: 1;
  }
  .does button {
    height: 30px;
    padding: 0 6px;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .does button:is(:hover, :focus-visible):enabled {
    background: rgba(255, 255, 255, 0.08);
    color: var(--gold-bright);
  }
  .does .no:is(:hover, :focus-visible):enabled {
    color: var(--bad);
  }
  .does .put {
    width: 40px;
    padding: 0;
  }
  .does button.put {
    font-size: 17px;
  }
  .does .put.there {
    color: var(--picked);
  }
</style>
