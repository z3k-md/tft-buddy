<script setup lang="ts">
  // One comp Explorer found, side by side with the others: how it's expected to place with what
  // the player has, how often it holds that, its board, and what each carry builds next.
  import { computed } from 'vue';
  import type { CatalogIndex } from './catalog';
  import { carryRows, fmtShare } from './explorer';
  import Face from './Face.vue';
  import { fmtAvg, fmtCount, fmtDelta, lineupUnits, tone } from './stats';
  import type { ExploreComp, StatsLineup } from './types';

  const props = defineProps<{
    index: CatalogIndex;
    comp: ExploreComp;
    lineup: StatsLineup | null;
    /** The comp's own carries. */
    core: readonly string[];
    held: readonly string[];
  }>();
  const emit = defineEmits<{ add: [] }>();
  const units = computed(() => lineupUnits(props.index, props.lineup?.unit_ids ?? [], props.core));
  const carries = computed(() => carryRows(props.index, props.comp, props.held));
</script>

<template>
  <article class="card">
    <div class="line">
      <h2 :title="comp.name">{{ comp.name }}</h2>
      <span class="muted">avg</span>
      <b class="place">{{ fmtAvg(comp.expected) }}</b>
    </div>
    <div class="line">
      <span
        v-if="held.length"
        class="muted"
        :title="`${fmtCount(comp.games)} of its ranked boards hold all of it`"
        >Fit {{ fmtShare(comp.fit) }}</span
      >
      <button
        class="add"
        :disabled="!lineup"
        :title="lineup ? `Add at level ${lineup.level} as a new comp` : ''"
        @click="emit('add')"
      >
        ＋ Add
      </button>
    </div>
    <div class="units">
      <Face v-for="u in units" :key="u.id" :index="index" :id="u.id" :class="{ carry: u.carry }" />
    </div>
    <div class="carries">
      <section v-for="c in carries" :key="c.unit_id">
        <div class="who">
          <Face :index="index" :id="c.unit_id" />
          <span class="name">{{ index.unit(c.unit_id)?.name ?? c.unit_id }}</span>
          <Face
            v-for="(item, i) in c.items"
            :key="i"
            :index="index"
            :id="item.id"
            :class="{ make: item.make }"
          />
          <span v-if="c.slot" class="slot">{{ c.slot }}</span>
        </div>
        <div v-for="n in c.next" :key="n.item_id" class="next">
          <Face :index="index" :id="n.item_id" :class="{ started: n.started }" />
          <span class="name">{{ index.item(n.item_id)?.name ?? n.item_id }}</span>
          <b :class="tone(n.delta)">{{ fmtDelta(n.delta) }}</b>
          <span class="muted" title="Finished builds with it">{{ fmtShare(n.used) }}</span>
        </div>
      </section>
    </div>
  </article>
</template>

<style scoped>
  .card {
    display: flex;
    flex-direction: column;
    min-width: 0;
    height: 384px;
    padding: 9px 10px 6px;
    background: rgba(5, 9, 14, 0.55);
    border: 1px solid var(--gold-line);
    border-radius: var(--radius);
  }
  .line {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  h2 {
    flex: 1;
    margin: 0;
    color: var(--text);
    font-family: inherit;
    font-size: var(--fs-body);
    font-weight: 600;
    letter-spacing: normal;
    text-transform: none;
  }
  h2,
  .name {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .place {
    font-size: 21px;
    line-height: 28px;
  }
  .muted {
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .add {
    margin-left: auto;
    padding: 1px 9px;
    background: transparent;
    border-color: var(--gold-line);
    color: var(--accent);
    font-size: var(--fs-caption);
    font-weight: 600;
  }
  .add:hover:not(:disabled) {
    color: var(--gold-bright);
    background: var(--accent-dim);
  }
  .units {
    display: flex;
    flex: none;
    gap: 2px;
    height: 23px;
    margin: 7px 0 10px;
  }
  .units .face {
    flex: 0 1 23px;
    height: 23px;
    border-width: 1px;
  }
  .units .carry {
    box-shadow: 0 0 0 1.5px var(--gold-bright);
  }
  .carries {
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
  }
  section {
    padding: 9px 0 7px;
    border-top: 1px solid var(--line);
  }
  .who,
  .next {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .who {
    margin-bottom: 4px;
  }
  .who .face {
    width: 31px;
    height: 31px;
  }
  .who .name {
    margin: 0 auto 0 3px;
  }
  .name {
    font-weight: 600;
  }
  .who .make {
    border-color: #5ee1bd;
  }
  .slot {
    display: grid;
    flex: none;
    place-items: center;
    width: 31px;
    height: 31px;
    border: 1.5px dashed var(--accent);
    border-radius: var(--radius);
    color: var(--accent);
    font-size: 12px;
    font-weight: 700;
  }
  .next {
    gap: 7px;
    height: 28px;
    padding: 0 4px;
  }
  .next:nth-child(odd) {
    background: var(--raised);
  }
  .next .face {
    position: relative;
    width: 24px;
    height: 24px;
    border-width: 1px;
  }
  .next .started::after {
    content: '';
    position: absolute;
    top: 0;
    right: 0;
    border: 5px solid;
    border-color: #5ee1bd #5ee1bd transparent transparent;
  }
  .next .muted {
    width: 34px;
    text-align: right;
  }
  .next .name {
    flex: 1;
  }
  .good {
    color: #5ee1bd;
  }
  .bad {
    color: #fa988d;
  }
</style>
