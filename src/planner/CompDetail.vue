<script setup lang="ts">
  // A Meta comp opened up: its board with the best items on each champion, and what changes it.
  // A click on an emblem, a swap or a champion who joins puts it on the board; another takes it off.
  import { computed, onActivated, onDeactivated, ref, watch } from 'vue';
  import type { PlannerBridge } from './bridge';
  import type { CatalogIndex } from './catalog';
  import {
    compAsk,
    NO_PICKS,
    toggleAdd,
    toggleEmblem,
    toggleSwap,
    useOpenComp,
    type CompPicks,
    type EmblemFilter,
  } from './comp';
  import { fmtShare } from './explorer';
  import Face from './Face.vue';
  import { fmtAvg, fmtCount, fmtDelta, grade, lineupUnits, pickLineup } from './stats';
  import type { StatsComp } from './types';

  const props = defineProps<{
    index: CatalogIndex;
    bridge: PlannerBridge;
    comp: StatsComp;
    /** Which ranked boards are on this PC. */
    boards: string;
    filter: EmblemFilter;
  }>();

  const lineup = computed(() =>
    lineupUnits(props.index, pickLineup(props.comp)?.unit_ids ?? [], []).map((u) => u.id)
  );
  const picks = ref<CompPicks>(NO_PICKS);
  // The filter can change the board it starts from.
  watch(
    () => lineup.value.join(),
    () => (picks.value = NO_PICKS)
  );

  const active = ref(true);
  onActivated(() => (active.value = true));
  onDeactivated(() => (active.value = false));
  const ask = () => compAsk(props.comp, lineup.value, props.filter, picks.value);
  const { result, error, busy, retry } = useOpenComp(props.bridge, ask, () => props.boards, active);

  const nameOf = (id: string) => props.index.unit(id)?.name ?? props.index.item(id)?.name ?? id;
  const emblemName = (id: string) =>
    props.index.trait(props.index.item(id)?.grants_trait ?? '')?.name ?? nameOf(id);
  const about = (id: string, n: number) =>
    `${nameOf(id)} · ${fmtCount(n)} ranked board${n === 1 ? '' : 's'}`;
  const swapped = (s: { out: string; into: string }) =>
    picks.value.swap?.out === s.out && picks.value.swap.into === s.into;
  const deltaClass = (d: number | null) => (d === null ? 'none' : grade('delta', d));
  const deltaText = (d: number | null) => (d === null ? '–' : fmtDelta(d));
  const size = computed(() => result.value?.board.length ?? 0);

  /** The comp with the picks as they are now, even while the board shown is still catching up. */
  const view = async () =>
    busy.value ? props.bridge.openComp(ask()).catch(() => null) : result.value;
  defineExpose({ view });
</script>

<template>
  <div class="detail" :aria-busy="busy">
    <div v-if="error" class="message" role="alert">
      <span>{{ error }}</span>
      <button @click="retry">Retry</button>
    </div>
    <template v-else-if="result">
      <div class="board">
        <div v-for="u in result.board" :key="u.unit_id" class="unit" :class="{ new: u.new }">
          <Face :index="index" :id="u.unit_id" />
          <span class="items">
            <Face v-for="(id, i) in u.item_ids" :key="i" :index="index" :id="id" />
          </span>
          <span class="who">{{ nameOf(u.unit_id) }}</span>
        </div>
      </div>
      <div class="facts">
        <span class="parts" title="Components a board uses">
          <span v-for="c in result.components.slice(0, 8)" :key="c.item_id">
            <Face :index="index" :id="c.item_id" />{{ c.per_board.toFixed(1) }}
          </span>
        </span>
        <span class="muted" title="Ranked boards with exactly these picks">
          <template v-if="result.avg_place !== null"
            >{{ fmtAvg(result.avg_place) }} at {{ size }} units ·
          </template>
          {{ fmtCount(result.games) }} {{ result.games === 1 ? 'board' : 'boards' }}
        </span>
      </div>
      <div class="columns">
        <section v-if="result.emblems.length" class="emblems" aria-label="Emblems">
          <h3>Emblems</h3>
          <button
            v-for="e in result.emblems"
            :key="e.item_id"
            class="pick"
            :aria-pressed="picks.emblem === e.item_id"
            :title="about(e.item_id, e.games)"
            @click="picks = toggleEmblem(picks, e.item_id)"
          >
            <Face :index="index" :id="e.item_id" />
            <span class="name">{{ emblemName(e.item_id) }}</span>
            <span v-for="h in e.holders" :key="h.unit_id" class="holder">
              <Face :index="index" :id="h.unit_id" />{{ fmtShare(h.share) }}
            </span>
            <b :class="deltaClass(e.delta)">{{ deltaText(e.delta) }}</b>
          </button>
        </section>
        <section v-if="result.adds.length" aria-label="Champions who join">
          <template v-for="(list, at) in result.adds" :key="list.size">
            <h3>{{ list.size }}th unit</h3>
            <button
              v-for="u in list.units"
              :key="u.unit_id"
              class="pick"
              :aria-pressed="list.picked === u.unit_id"
              :title="about(u.unit_id, u.games)"
              @click="picks = toggleAdd(picks, result!.adds, at, u.unit_id)"
            >
              <Face :index="index" :id="u.unit_id" />
              <span class="name">{{ nameOf(u.unit_id) }}</span>
              <span class="holder">{{ fmtShare(u.share) }}</span>
              <b :class="deltaClass(u.delta)">{{ deltaText(u.delta) }}</b>
            </button>
          </template>
        </section>
        <section v-if="result.swaps.length" aria-label="Swaps">
          <h3>Swaps</h3>
          <button
            v-for="s in result.swaps"
            :key="s.out + s.into"
            class="pick"
            :aria-pressed="swapped(s)"
            :aria-label="`${nameOf(s.into)} for ${nameOf(s.out)}`"
            :title="about(s.into, s.games)"
            @click="picks = toggleSwap(picks, s)"
          >
            <Face :index="index" :id="s.out" />
            <span class="muted" aria-hidden="true">→</span>
            <Face :index="index" :id="s.into" />
            <span class="name">{{ nameOf(s.into) }}</span>
            <b :class="deltaClass(s.delta)">{{ deltaText(s.delta) }}</b>
          </button>
        </section>
      </div>
    </template>
  </div>
</template>

<style scoped>
  .detail {
    grid-column: 1 / -1;
    min-height: 470px;
    padding-top: 4px;
    font-size: var(--fs-small);
    cursor: default;
  }
  /* Only an answer that takes a while dims the last one. */
  .detail[aria-busy='true'] {
    opacity: 0.5;
    transition: opacity 0s 0.25s;
  }
  .board {
    display: flex;
    gap: 6px;
  }
  .unit {
    flex: 0 1 66px;
    min-width: 0;
    text-align: center;
  }
  .unit > .face {
    width: 52px;
    height: 52px;
    margin: 0 auto;
  }
  .unit.new > .face {
    box-shadow: 0 0 0 2px var(--picked);
  }
  .items {
    display: flex;
    justify-content: center;
    gap: 1px;
    height: 20px;
    margin-top: 4px;
  }
  .items .face {
    width: 20px;
    height: 20px;
    border-width: 1px;
  }
  .who {
    display: block;
    margin-top: 2px;
    overflow: hidden;
    color: var(--muted);
    font-size: 11.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .facts {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 10px 0 12px;
    padding: 7px 0;
    border: solid var(--line);
    border-width: 1px 0;
    white-space: nowrap;
  }
  .parts,
  .parts > span,
  .holder {
    display: flex;
    align-items: center;
  }
  .parts {
    gap: 11px;
  }
  .parts > span {
    gap: 4px;
  }
  .parts .face {
    width: 22px;
    height: 22px;
    border-width: 1px;
  }
  .columns {
    display: flex;
    gap: 14px;
  }
  .columns section {
    flex: 1 1 0;
    min-width: 0;
  }
  /* Its rows name their holders too. */
  .columns .emblems {
    flex-grow: 1.5;
  }
  h3 {
    margin: 0 0 4px;
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 400;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .pick + h3 {
    margin-top: 12px;
  }
  .pick {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: 32px;
    padding: 0 6px 0 3px;
    background: none;
    border-color: transparent;
    text-align: left;
  }
  .pick:hover {
    background: var(--accent-dim);
  }
  .pick[aria-pressed='true'] {
    border-color: var(--picked);
    background: rgba(31, 229, 229, 0.09);
  }
  .pick .face {
    width: 24px;
    height: 24px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .holder {
    gap: 2px;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .holder .face {
    width: 18px;
    height: 18px;
  }
  .pick b {
    min-width: 38px;
    text-align: right;
  }
  .muted,
  .none {
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .message {
    display: grid;
    justify-items: center;
    gap: 12px;
    padding-top: 110px;
    color: var(--muted);
  }
  .message button {
    height: 30px;
    background: transparent;
    border-color: var(--gold-line);
    color: var(--accent);
    font-weight: 600;
  }
</style>
