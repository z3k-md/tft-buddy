<script setup lang="ts">
  // The item strip under the board: for the champion clicked on the board, how its finished
  // builds and single items placed in ranked games this patch (the stats pack, ranked by Rust's
  // `stats_builds`). Every craftable item is always in view: a click puts one in the next of the
  // three slots, the same one as often as wanted, and both lists re-rank around what is held.
  // With three held they rank the choices for the third, and a click swaps it. Few games are
  // dimmed, never hidden. The held items are this screen's alone: they never touch the plan.
  import { computed, ref, watch } from 'vue';
  import Art from './Art.vue';
  import type { PlannerBridge } from './bridge';
  import { costVar, type CatalogIndex } from './catalog';
  import { byComponents, holdItem, ordinal } from './items';
  import { fmtAvg, fmtCount, fmtDelta, THIN, tone } from './stats';
  import type { BuildRow, Builds } from './types';
  import { useIcons } from '../art';

  const props = defineProps<{
    index: CatalogIndex;
    bridge: PlannerBridge;
    /** The champion clicked on the board; null when none is. */
    unitId: string | null;
    /** The plan has units to click. */
    hasUnits: boolean;
    /** The items the builds count (the stats pack's craftable completed items). */
    items: readonly string[];
  }>();
  const emit = defineEmits<{ close: [] }>();

  const icons = useIcons();
  const SLOTS = [0, 1, 2];

  const holding = ref<string[]>([]);
  const builds = ref<Builds | null>(null);
  let asked = 0;

  async function load() {
    const n = ++asked;
    const unit = props.unitId;
    if (!unit) {
      builds.value = null;
      return;
    }
    try {
      const b = await props.bridge.statsBuilds(unit, [...holding.value]);
      if (n === asked) builds.value = b;
    } catch {
      if (n === asked) builds.value = null;
    }
  }
  watch(
    () => props.unitId,
    () => {
      holding.value = [];
      void load();
    },
    { immediate: true }
  );
  // A new overview (a refresh, another server) may carry another pack: ask again.
  watch(
    () => props.items,
    () => void load()
  );

  function setHolding(ids: string[]) {
    holding.value = ids;
    void load();
  }
  const hold = (id: string) => setHolding(holdItem(holding.value, id));
  const drop = (at: number) => setHolding(holding.value.filter((_, i) => i !== at));
  /** Takes the last copy of an item off. */
  function dropLast(id: string) {
    const at = holding.value.lastIndexOf(id);
    if (at >= 0) drop(at);
  }

  function item(id: string) {
    const i = props.index.item(id);
    return { id, name: i?.name ?? id, src: icons.item(id, i?.icon ?? null) };
  }

  /** Every item the builds count, by component. */
  const palette = computed(() =>
    byComponents(props.items.flatMap((id) => props.index.item(id) ?? [])).map((i) => item(i.id))
  );
  /** Items some copy added to the held ones; the rest are dimmed, and can still be picked. */
  const played = computed(() => new Set(builds.value?.items.map((r) => r.item_ids[0])));

  const unit = computed(() => (props.unitId ? props.index.unit(props.unitId) : undefined));
  const name = computed(() => unit.value?.name ?? props.unitId ?? '');
  /** The items the lists are ranked around: with three held, the first two. */
  const kept = computed(() => (builds.value?.holding ?? []).slice(0, 2));
  /** With three held, the third: its rows are lit. */
  const third = computed(() => builds.value?.holding[2] ?? null);
  /** What the held items did for the champion, against its average. */
  const gain = computed(() => {
    const b = builds.value;
    return b?.held && b.average && b.holding.length ? b.held.avg_place - b.average.avg_place : null;
  });
  const itemsTitle = computed(() => ['Items', '2nd item', '3rd item'][kept.value.length]);

  /** An item's name in the list; one already held reads as the next copy ("2nd Rageblade"). */
  function rowName(id: string) {
    const copies = kept.value.filter((h) => h === id).length;
    return copies ? `${ordinal(copies + 1)} ${item(id).name}` : item(id).name;
  }
  function rowTitle(r: BuildRow) {
    const names = r.item_ids.map((id) => item(id).name).join(', ');
    return `${names}: ${fmtAvg(r.avg_place)} avg on ${fmtCount(r.count)} games`;
  }
  const deltaTitle = computed(() =>
    kept.value.length
      ? `Average placement against every ${name.value} holding ${kept.value.map((id) => item(id).name).join(' and ')}. Lower is better.`
      : `Average placement against every ${name.value}. Lower is better.`
  );
</script>

<template>
  <div class="strip">
    <p v-if="!unitId" class="hint">
      {{ hasUnits ? 'Click a champion on the board for its item builds' : '' }}
    </p>
    <template v-else>
      <div class="head">
        <span class="who" :style="{ '--cost': costVar(unit?.cost ?? 1) }">
          <span class="face"
            ><Art :src="icons.unit(unitId, unit?.icon ?? null)" :label="name"
          /></span>
          {{ name }}
        </span>
        <span class="slots">
          <template v-for="i in SLOTS" :key="i">
            <button
              v-if="holding[i]"
              class="slot full"
              :title="`${item(holding[i]).name}: click to remove`"
              :aria-label="`Remove ${item(holding[i]).name}`"
              @click="drop(i)"
            >
              <Art :src="item(holding[i]).src" :label="item(holding[i]).name" />
            </button>
            <span v-else class="slot" />
          </template>
        </span>
        <span v-if="builds?.held" class="sum" :class="{ thin: builds.held.count < THIN }">
          <b>{{ fmtAvg(builds.held.avg_place) }}</b>
          <span
            v-if="gain !== null"
            class="delta"
            :class="tone(gain)"
            :title="`Against ${name}’s average, ${fmtAvg(builds.average!.avg_place)}`"
            >{{ fmtDelta(gain) }}</span
          >
          <span class="muted">{{ fmtCount(builds.held.count, true) }} games</span>
        </span>
        <span v-else-if="builds" class="sum muted">No games</span>
        <button
          class="close"
          title="Close (Esc)"
          aria-label="Close the item builds"
          @click="emit('close')"
        >
          ×
        </button>
      </div>

      <div class="palette" role="group" aria-label="Items">
        <button
          v-for="i in palette"
          :key="i.id"
          class="pick"
          :class="{ held: holding.includes(i.id), rare: builds && !played.has(i.id) }"
          :title="i.name"
          :aria-label="i.name"
          @click="hold(i.id)"
          @contextmenu.prevent="dropLast(i.id)"
        >
          <Art :src="i.src" :label="i.name" />
        </button>
      </div>

      <div v-if="builds?.items.length" class="lists">
        <section>
          <h4>Builds</h4>
          <div class="rows">
            <div
              v-for="r in builds.builds"
              :key="r.item_ids.join('+')"
              class="row"
              :class="{ thin: r.thin, on: third === r.item_ids[2] }"
              :title="rowTitle(r)"
            >
              <template v-for="(id, k) in r.item_ids" :key="k">
                <span v-if="k < kept.length" class="icon kept"
                  ><Art :src="item(id).src" :label="item(id).name"
                /></span>
                <button
                  v-else
                  class="icon"
                  :title="item(id).name"
                  :aria-label="`Add ${item(id).name}`"
                  @click="hold(id)"
                >
                  <Art :src="item(id).src" :label="item(id).name" />
                </button>
              </template>
              <span class="delta" :class="tone(r.delta)" :title="deltaTitle">{{
                fmtDelta(r.delta)
              }}</span>
              <span class="n">{{ fmtCount(r.count, true) }}</span>
            </div>
          </div>
        </section>
        <section>
          <h4>{{ itemsTitle }}</h4>
          <div class="rows">
            <button
              v-for="r in builds.items"
              :key="r.item_ids[0]"
              class="row next"
              :class="{ thin: r.thin, on: third === r.item_ids[0] }"
              :title="rowTitle(r)"
              @click="hold(r.item_ids[0])"
            >
              <span class="icon"
                ><Art :src="item(r.item_ids[0]).src" :label="item(r.item_ids[0]).name"
              /></span>
              <span class="item-name">{{ rowName(r.item_ids[0]) }}</span>
              <span class="delta" :class="tone(r.delta)" :title="deltaTitle">{{
                fmtDelta(r.delta)
              }}</span>
              <span class="n">{{ fmtCount(r.count, true) }}</span>
            </button>
          </div>
        </section>
      </div>
      <p v-else-if="builds" class="hint">No ranked games with these yet.</p>
    </template>
  </div>
</template>

<style scoped>
  /* Takes what the board leaves of the column; only the two lists scroll. */
  .strip {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    margin-top: 12px;
  }

  button {
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .hint {
    margin: 0;
    color: var(--faint);
    font-size: var(--fs-caption);
  }

  .muted {
    color: var(--muted);
  }

  .head {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 30px;
  }

  .who {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    font-weight: 600;
    white-space: nowrap;
  }

  .face {
    width: 28px;
    height: 28px;
    border: 1.5px solid var(--cost);
    border-radius: 2px;
    overflow: hidden;
  }

  .slots {
    display: flex;
    gap: 5px;
  }

  .slot {
    width: 30px;
    height: 30px;
    border: 1px dashed var(--gold-line);
    border-radius: 2px;
    overflow: hidden;
  }

  .slot.full {
    border: 1px solid var(--accent);
  }

  .slot.full:hover {
    border-color: var(--low);
  }

  .slot.full:hover :deep(.art) {
    opacity: 0.45;
  }

  .sum {
    display: flex;
    align-items: baseline;
    gap: 9px;
    margin-left: auto;
    font-size: var(--fs-caption);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .sum b {
    font-size: var(--fs-body);
    font-weight: 600;
  }

  .close {
    width: 24px;
    height: 24px;
    border-radius: 2px;
    color: var(--faint);
    font-size: var(--fs-body);
    line-height: 1;
  }

  .close:hover {
    background: rgba(255, 255, 255, 0.08);
    color: var(--text);
  }

  .palette {
    flex: none;
    display: grid;
    grid-template-columns: repeat(18, minmax(0, 1fr));
    gap: 3px;
  }

  .pick {
    aspect-ratio: 1;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 2px;
    overflow: hidden;
  }

  .pick.rare {
    opacity: 0.35;
  }

  .pick.held {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
    opacity: 1;
  }

  .pick:hover {
    border-color: var(--gold-bright);
    opacity: 1;
  }

  .lists {
    flex: 1;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-template-rows: minmax(0, 1fr);
    gap: 16px;
    min-height: 0;
  }

  section {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  h4 {
    flex: none;
    margin: 0 0 2px;
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 600;
  }

  .rows {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-gutter: stable;
    scrollbar-width: thin;
    scrollbar-color: var(--border) transparent;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 3px;
    width: 100%;
    height: 28px;
    padding: 0 2px;
    border-radius: 2px;
    font-size: var(--fs-caption);
    font-variant-numeric: tabular-nums;
    text-align: left;
  }

  .row.next:hover {
    background: rgba(255, 255, 255, 0.05);
  }

  .thin {
    opacity: 0.5;
  }

  .row.on {
    background: var(--accent-dim);
    opacity: 1;
  }

  .icon {
    flex: none;
    width: 24px;
    height: 24px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 2px;
    overflow: hidden;
  }

  button.icon:hover {
    border-color: var(--gold-bright);
  }

  .icon.kept {
    opacity: 0.35;
  }

  .item-name {
    min-width: 0;
    margin-left: 5px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .delta {
    font-weight: 700;
  }

  .row .delta {
    flex: none;
    margin-left: auto;
    padding-left: 6px;
  }

  .n {
    flex: none;
    width: 46px;
    color: var(--muted);
    text-align: right;
  }

  .good {
    color: var(--cost-2);
  }

  .bad {
    color: var(--low);
  }
</style>
