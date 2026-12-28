<script setup lang="ts">
  // One emblem's stats, opened from its tile on the Emblems tab: the average placement of
  // boards holding it, coloured by how that compares with boards at the same final level without
  // it, which comps did best with it, each with its board (Add makes the comp a new plan) and which champions did best holding it (a click adds the
  // champion). Rows rank as the builds do: under 25 boards dropped, solid rows on delta plus its
  // noise, then thin rows, dimmed.
  import { computed } from 'vue';
  import Art from './Art.vue';
  import { costVar, type CatalogIndex, type Emblem } from './catalog';
  import Face from './Face.vue';
  import {
    fmtAvg,
    fmtCount,
    fmtDelta,
    lineupUnits,
    pickLineup,
    rankRows,
    THIN,
    tone,
  } from './stats';
  import type { StatsComp, StatsEmblem } from './types';
  import EmblemCounter from './EmblemCounter.vue';
  import { useIcons } from '../art';
  import { tips } from './tips';

  const props = defineProps<{
    index: CatalogIndex;
    emblem: Emblem;
    stats: StatsEmblem | undefined;
    comps: Map<string, StatsComp>;
    held: number;
  }>();
  const emit = defineEmits<{
    back: [];
    adjust: [traitId: string, add: boolean];
    addComp: [comp: StatsComp];
    addUnit: [unitId: string];
  }>();

  const icons = useIcons();
  const MAX_ROWS = 8;

  const comps = computed(() =>
    rankRows(props.stats?.comps ?? [])
      .flatMap((r) => {
        const comp = props.comps.get(r.key);
        // The board Add makes.
        const lineup = comp && pickLineup(comp);
        if (!lineup) return [];
        return [{ ...r, comp, units: lineupUnits(props.index, lineup.unit_ids, comp.carries) }];
      })
      .slice(0, MAX_ROWS)
  );
  const holders = computed(() =>
    rankRows(props.stats?.holders ?? [])
      .map((r) => ({ ...r, unit: props.index.unit(r.unit_id) }))
      .slice(0, MAX_ROWS)
  );
</script>

<template>
  <div class="estats">
    <div class="head">
      <button class="back" title="Back to the emblems" aria-label="Back" @click="emit('back')">
        <svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">
          <path
            d="M12.5 4.5 7 10l5.5 5.5"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
      </button>
      <span class="icon"
        ><Art :src="icons.emblem(emblem.item.id, emblem.item.icon)" :label="emblem.trait.name"
      /></span>
      <span class="title">{{ emblem.item.name }}</span>
      <EmblemCounter
        :name="emblem.item.name"
        :count="held"
        @adjust="(add) => emit('adjust', emblem.trait.id, add)"
      />
    </div>

    <template v-if="stats">
      <div class="average">
        <span>Average placement</span>
        <b :class="tone(stats.delta ?? 0)">{{ fmtAvg(stats.avg_place) }}</b>
        <span
          v-if="stats.delta !== null"
          class="delta"
          :class="tone(stats.delta)"
          title="Against boards at the same level without it. Lower is better."
          >{{ fmtDelta(stats.delta) }}</span
        >
        <span class="games">{{ fmtCount(stats.count) }} games</span>
      </div>

      <div v-if="comps.length" class="section">
        <div class="section-head">Best comps with {{ emblem.item.name }}</div>
        <div v-for="r in comps" :key="r.key" class="comp" :class="{ thin: r.count < THIN }">
          <div class="row">
            <span class="name" :title="r.comp.name">{{ r.comp.name }}</span>
            <span
              class="delta"
              :class="tone(r.delta)"
              :title="'Against the comp’s other boards at the same level'"
              >{{ fmtDelta(r.delta) }}</span
            >
            <span class="n">{{ fmtCount(r.count, true) }}</span>
            <button
              class="add"
              title="Add the comp as a new board"
              @click="emit('addComp', r.comp)"
            >
              Add
            </button>
          </div>
          <div class="units">
            <Face
              v-for="u in r.units"
              :id="u.id"
              :key="u.id"
              :index="index"
              :class="{ carry: u.carry }"
            />
          </div>
        </div>
      </div>

      <div v-if="holders.length" class="section">
        <div class="section-head">Best emblem holders</div>
        <button
          v-for="r in holders"
          :key="r.unit_id"
          class="row holder"
          :class="{ thin: r.count < THIN }"
          :title="`Add ${r.unit?.name ?? r.unit_id} to the plan`"
          @click="emit('addUnit', r.unit_id)"
        >
          <span class="name">
            <span
              class="face"
              :style="{ '--cost': costVar(r.unit?.cost ?? 1) }"
              @pointerenter="
                tips.enter({ kind: 'unit', id: r.unit_id }, $event.currentTarget as Element)
              "
              @pointerleave="tips.leave()"
              ><Art
                :src="icons.unit(r.unit_id, r.unit?.icon ?? null)"
                :label="r.unit?.name ?? r.unit_id"
            /></span>
            {{ r.unit?.name ?? r.unit_id }}
          </span>
          <span
            class="delta"
            :class="tone(r.delta)"
            :title="'Against boards at the same level where it stood without one'"
            >{{ fmtDelta(r.delta) }}</span
          >
          <span class="n">{{ fmtCount(r.count, true) }}</span>
          <span class="plus" aria-hidden="true">+</span>
        </button>
      </div>
    </template>
    <p v-else class="summary">Not enough ranked games with this emblem yet.</p>
  </div>
</template>

<style scoped>
  .estats {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .back {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 2px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }

  .back:hover {
    color: var(--text);
    border-color: var(--gold-line);
  }

  .icon {
    width: 30px;
    height: 30px;
  }

  .icon :deep(.art) {
    object-fit: contain;
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .summary {
    margin: 0 2px;
    color: var(--muted);
    font-size: var(--fs-caption);
  }

  .average {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 2px;
    font-size: var(--fs-small);
    font-variant-numeric: tabular-nums;
  }

  .average b {
    font-size: 22px;
    line-height: 1;
  }

  .games {
    margin-left: auto;
    color: var(--muted);
    font-size: var(--fs-caption);
  }

  .section {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .section-head {
    margin: 6px 2px 4px;
    font-size: var(--fs-caption);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--muted);
  }

  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 44px 40px 42px;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 0 6px;
    border: 0;
    border-radius: 2px;
    background: transparent;
    color: var(--text);
    font-size: var(--fs-caption);
    font-variant-numeric: tabular-nums;
    text-align: left;
  }

  .thin {
    opacity: 0.5;
  }

  .comp {
    padding: 3px 0 8px;
  }

  .comp + .comp {
    border-top: 1px solid var(--line);
  }

  .comp .name {
    font-weight: 600;
  }

  /* The comp's board: ten champions fit. */
  .units {
    display: flex;
    gap: 3px;
    padding: 1px 6px 0;
  }

  .units .face {
    flex: 0 1 31px;
    min-width: 0;
    height: 31px;
    border: 1.5px solid var(--rim);
  }

  .units .carry {
    box-shadow: 0 0 0 1.5px var(--gold-bright);
  }

  .holder {
    cursor: pointer;
  }

  .holder:hover {
    background: rgba(255, 255, 255, 0.05);
  }

  .name {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    overflow: hidden;
    font-size: var(--fs-small);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .face {
    flex: none;
    width: 24px;
    height: 24px;
    border: 1.5px solid var(--cost);
    border-radius: 2px;
    overflow: hidden;
  }

  .delta {
    font-weight: 700;
    text-align: right;
  }

  .good {
    color: var(--cost-2);
  }

  .bad {
    color: var(--low);
  }

  .n {
    color: var(--muted);
    text-align: right;
  }

  .add {
    height: 22px;
    padding: 0;
    border: 1px solid var(--gold-line);
    border-radius: 2px;
    background: transparent;
    color: var(--accent);
    font-size: var(--fs-caption);
    font-weight: 600;
    cursor: pointer;
  }

  .add:hover {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }

  .plus {
    color: var(--faint);
    text-align: center;
  }

  .holder:hover .plus {
    color: var(--accent);
  }
</style>
