<script setup lang="ts">
  // Ranked comps in the Comps library, each by its most played late board. The column headings
  // sort them, and each number is coloured by how it compares with an average player's. With the
  // ranked boards on this PC, a click opens a comp up (CompDetail), one at a time, and the list can
  // count only boards with an emblem, or only those without.
  import { computed, nextTick, ref, useTemplateRef } from 'vue';
  import Art from './Art.vue';
  import type { PlannerBridge } from './bridge';
  import { costVar, type CatalogIndex } from './catalog';
  import { boardToAdd, type CompBoard, type EmblemFilter } from './comp';
  import CompDetail from './CompDetail.vue';
  import { fmtAvg, fmtCount, grade, lineupUnits, pickLineup, type CompSort } from './stats';
  import type { StatsComp } from './statsTypes';
  import { useIcons } from '../art';
  import { tips } from './tips';

  const props = defineProps<{
    index: CatalogIndex;
    bridge: PlannerBridge;
    comps: StatsComp[];
    cursor: number;
    sort: CompSort;
    /** Sorted worst first. */
    flip: boolean;
    /** Which ranked boards are on this PC; null leaves every comp closed. */
    boards: string | null;
    /** Which boards count; null when they can't be told apart. */
    emblems: EmblemFilter | null;
  }>();
  const emit = defineEmits<{
    add: [comp: StatsComp, board: CompBoard];
    hover: [i: number];
    sort: [by: CompSort];
    emblems: [filter: EmblemFilter];
  }>();
  const icons = useIcons();

  const COLUMNS: [CompSort, string, string][] = [
    ['avg_place', 'Avg', 'Average placement'],
    ['top4_rate', 'Top 4', 'Share of boards placing 1st to 4th'],
    ['win_rate', 'Win', 'Share of boards placing 1st'],
    ['count', 'Plays', 'Ranked boards'],
  ];
  const percent = (rate: number) => `${(rate * 100).toFixed(1)}%`;

  const FILTERS: [EmblemFilter, string][] = [
    ['any', 'Any'],
    ['without', 'Without'],
    ['with', 'With'],
  ];

  const opened = ref<string | null>(null);
  const openKey = computed(() => (props.boards ? opened.value : null));
  const detail = useTemplateRef<InstanceType<typeof CompDetail>[]>('detail');
  const rows = useTemplateRef<HTMLElement[]>('rows');
  async function toggle(c: StatsComp) {
    if (!props.boards) return;
    tips.close();
    opened.value = opened.value === c.key ? null : c.key;
    await nextTick();
    rows.value?.find((el) => el.dataset.key === opened.value)?.scrollIntoView({ block: 'nearest' });
  }

  /** Adds the comp's board: the one shown, when it is open. */
  async function add(c: StatsComp) {
    const open = openKey.value === c.key ? detail.value?.[0] : undefined;
    const board = boardToAdd(props.index, c, (await open?.view()) ?? null);
    if (board) emit('add', c, board);
  }

  /** Enter in the search box: adds the highlighted comp. */
  function commit() {
    const c = props.comps[props.cursor];
    if (c) add(c);
  }

  defineExpose({ commit });
</script>

<template>
  <div class="meta">
    <div class="labels">
      <span class="emblems">
        <template v-if="emblems">
          Emblems
          <span class="segments" role="radiogroup" aria-label="Boards with emblems">
            <button
              v-for="[f, label] in FILTERS"
              :key="f"
              role="radio"
              :aria-checked="emblems === f"
              @click="emit('emblems', f)"
            >
              {{ label }}
            </button>
          </span>
        </template>
      </span>
      <button
        v-for="[by, label, title] in COLUMNS"
        :key="by"
        class="sort"
        :class="{ on: sort === by }"
        :title="title"
        :aria-label="`Sort by ${title.toLowerCase()}`"
        :aria-pressed="sort === by"
        @click="emit('sort', by)"
      >
        {{ label }}<span class="dir" aria-hidden="true">{{ flip ? '▲' : '▼' }}</span>
      </button>
    </div>
    <div class="scroll">
      <div
        v-for="(c, i) in comps"
        :key="c.key"
        ref="rows"
        :data-key="c.key"
        class="comp"
        :class="{ opens: boards, open: openKey === c.key }"
        :aria-current="i === cursor"
        @pointermove="emit('hover', i)"
      >
        <div class="lineup" @click="toggle(c)">
          <button v-if="boards" class="name" :aria-expanded="openKey === c.key">
            {{ c.name }}
          </button>
          <div v-else class="name" :title="c.name">{{ c.name }}</div>
          <div v-if="openKey !== c.key" class="units">
            <span
              v-for="u in lineupUnits(index, pickLineup(c)?.unit_ids ?? [], c.carries)"
              :key="u.id"
              class="unit"
              :class="{ carry: u.carry }"
              :style="{ '--cost': costVar(u.unit?.cost ?? 1) }"
              @pointerenter="
                tips.enter({ kind: 'unit', id: u.id }, $event.currentTarget as Element)
              "
              @pointerleave="tips.leave()"
            >
              <Art :src="icons.unit(u.id, u.unit?.icon ?? null)" :label="u.unit?.name ?? u.id" />
            </span>
          </div>
        </div>
        <b :class="grade('avg_place', c.avg_place)">{{ fmtAvg(c.avg_place) }}</b>
        <span :class="grade('top4_rate', c.top4_rate)">{{ percent(c.top4_rate) }}</span>
        <span :class="grade('win_rate', c.win_rate)">{{ percent(c.win_rate) }}</span>
        <span class="plays" :title="`${fmtCount(c.count)} ranked boards`">{{
          fmtCount(c.count, true)
        }}</span>

        <button class="add" :title="`Add ${c.name} as a new board`" @click="add(c)">Add</button>
        <CompDetail
          v-if="boards && openKey === c.key"
          ref="detail"
          :index="index"
          :bridge="bridge"
          :comp="c"
          :boards="boards"
          :filter="emblems ?? 'any'"
        />
      </div>
      <p v-if="!comps.length" class="empty">No matching meta comps.</p>
    </div>
  </div>
</template>

<style scoped>
  .meta {
    display: flex;
    flex-direction: column;
    min-height: 0;
    font-variant-numeric: tabular-nums;
  }
  .scroll {
    display: flex;
    flex-direction: column;
    gap: 6px;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-gutter: stable;
    padding-right: 4px;
  }
  .labels,
  .comp {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 50px 54px 54px 56px 58px;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
    border: 1px solid transparent;
  }
  .labels {
    padding-top: 0;
    padding-right: 26px;
  }
  .labels .sort {
    position: relative;
    height: 22px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: var(--fs-caption);
    letter-spacing: 0.04em;
    text-align: right;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .labels .sort:hover {
    color: var(--text);
  }
  .labels .sort.on {
    color: var(--accent);
  }
  /* Hangs off the heading, so sorting moves no column. */
  .dir {
    position: absolute;
    top: 50%;
    left: calc(100% + 2px);
    font-size: 7px;
    transform: translateY(-50%);
    visibility: hidden;
  }
  .on .dir {
    visibility: visible;
  }
  .emblems,
  .segments {
    display: flex;
    align-items: center;
  }
  .emblems {
    gap: 9px;
    color: var(--muted);
    font-size: var(--fs-caption);
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .segments {
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .segments button {
    height: 24px;
    padding: 0 10px;
    background: none;
    border: 0;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .segments button:hover {
    color: var(--text);
  }
  .segments [aria-checked='true'] {
    background: var(--accent-dim);
    color: var(--gold-bright);
  }
  .comp > b,
  .comp > span {
    font-size: var(--fs-small);
    font-weight: 600;
    text-align: right;
  }
  .comp > b {
    font-size: var(--fs-body);
    font-weight: 700;
  }
  .comp > .plays {
    color: var(--muted);
    font-weight: 400;
  }
  .comp {
    flex: none;
    background: var(--raised);
    border-color: var(--line);
    border-radius: var(--radius);
  }
  .comp[aria-current='true'] {
    border-color: var(--accent);
    background: rgba(255, 255, 255, 0.06);
  }
  .comp.open {
    border-color: var(--gold-line);
  }
  .opens .lineup {
    cursor: pointer;
  }
  button.name {
    display: block;
    max-width: 100%;
    height: auto;
    padding: 0;
    background: none;
    border: 0;
    font-size: inherit;
    text-align: left;
  }
  button.name::after {
    content: '▸';
    display: inline-block;
    margin-left: 7px;
    color: var(--muted);
    font-size: 11px;
  }
  .open button.name {
    margin: 0;
    font-size: var(--fs-title);
  }
  .open button.name::after {
    transform: rotate(90deg);
  }
  .opens .lineup:hover .name {
    color: var(--gold-bright);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    margin-bottom: 5px;
  }
  .units {
    display: flex;
    gap: 3px;
  }
  .unit {
    min-width: 0;
    width: 30px;
    aspect-ratio: 1;
    border: 1.5px solid var(--cost);
    border-radius: 2px;
    overflow: hidden;
  }
  .unit.carry {
    box-shadow: 0 0 0 1.5px var(--gold-bright);
  }
  .add {
    font-size: var(--fs-small);
    font-weight: 600;
    padding: 0;
    height: var(--ctl);
    background: transparent;
    border-color: var(--gold-line);
    color: var(--accent);
  }
  .add:hover {
    color: var(--gold-bright);
    background: var(--accent-dim);
  }
  .empty {
    color: var(--muted);
    font-size: var(--fs-small);
  }
</style>
