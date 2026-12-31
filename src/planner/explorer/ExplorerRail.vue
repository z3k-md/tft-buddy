<script setup lang="ts">
  // What Explorer counts: its filters, the final levels, and the planner's champions to filter by.
  import { MAX_FILTERS } from '../../contract';
  import { computed, shallowRef, watch } from 'vue';
  import Average from '../parts/Average.vue';
  import type { CatalogIndex } from '../catalog';
  import type { Explorer } from './explorer';
  import { unitsAlone } from './cards';
  import ExplorerChain from './ExplorerChain.vue';
  import ExplorerItemPicker from './ExplorerItemPicker.vue';
  import Face from '../parts/Face.vue';
  import { covers, LEVELS } from '../levels';
  import type { PlanView } from '../planView';
  import SectionHead from '../../ui/SectionHead.vue';
  import { fmtCount } from '../../ui/numbers';

  const props = defineProps<{
    index: CatalogIndex;
    explorer: Explorer;
    plan: PlanView;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const { table } = props.explorer;
  const { cards, levels, pickLevel, clear, hold } = props.explorer.filters;
  const { toggleUnit, addUnits, canAddUnits } = props.explorer.filters;

  const team = computed(() => [...props.plan.copies.keys()].filter((id) => props.index.unit(id)));
  const wanted = computed(() => new Set(unitsAlone(cards.value)));
  /** There are filters enough left for all of them. */
  const room = computed(() => canAddUnits(team.value));

  /** The card an item is being picked for, and what was clicked to. */
  const picking = shallowRef<{ at: number; opener: HTMLElement } | null>(null);
  const pick = (at: number, opener: HTMLElement) =>
    (picking.value = picking.value?.opener === opener ? null : { at, opener });
  watch(cards, () => (picking.value = null));
</script>

<template>
  <aside class="rail">
    <SectionHead :title="cards.length ? `Filters · ${cards.length}/${MAX_FILTERS}` : 'Filters'">
      <button v-if="cards.length || levels" class="link" @click="clear">Clear</button>
    </SectionHead>
    <div class="filters">
      <ExplorerChain
        v-if="cards.length"
        :index="index"
        :filters="explorer.filters"
        :style-at="styleAt"
        @pick="pick"
      />
      <p v-else class="muted">
        {{ levels ? 'Final level only' : 'All games' }}
      </p>
    </div>
    <SectionHead title="Final level" />
    <div class="levels">
      <button
        v-for="(level, at) in LEVELS"
        :key="level.label"
        :aria-pressed="!!levels && covers(levels, at)"
        :aria-label="`Level ${level.label}`"
        :title="table ? `${fmtCount(table.levels[at].boards)} games` : undefined"
        @click="pickLevel(at)"
      >
        {{ level.label }}<Average :of="table?.levels[at].average ?? null" />
      </button>
    </div>
    <template v-if="team.length">
      <SectionHead title="Your board">
        <button
          v-if="team.some((id) => !wanted.has(id))"
          class="link"
          :disabled="!room"
          :title="room ? 'Filter by every champion on your board' : 'Not enough filters left'"
          @click="addUnits(team)"
        >
          Filter by all
        </button>
      </SectionHead>
      <div class="team">
        <button
          v-for="id in team"
          :key="id"
          :aria-pressed="wanted.has(id)"
          :disabled="!wanted.has(id) && !canAddUnits([id])"
          :aria-label="`Filter by ${index.nameOf(id)}`"
          @click="toggleUnit(id)"
        >
          <Face :id="id" :index="index" />
        </button>
      </div>
    </template>
    <ExplorerItemPicker
      v-if="picking"
      :key="`${picking.at} ${picking.opener.offsetLeft}`"
      :index="index"
      :unit-id="cards[picking.at].term.id"
      :table="table"
      :opener="picking.opener"
      @pick="(id) => picking && hold(picking.at, id)"
      @close="picking = null"
    />
  </aside>
</template>

<style scoped>
  .rail {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 10px 12px 12px 14px;
    border-right: 1px solid var(--line);
    background: var(--well);
    font-variant-numeric: tabular-nums;
  }
  .rail > * {
    flex: none;
  }
  .rail > .filters {
    flex: 0 1 auto;
    min-height: 40px;
    padding: 8px 8px 0 0;
    /* The scrollbar is beside them, not over them. */
    margin-right: -8px;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--gold-dark) transparent;
  }
  .filters p {
    margin: 4px 0;
    font-size: var(--fs-small);
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .link:hover {
    color: var(--text);
  }
  .levels {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 1px;
    margin-top: 8px;
    border: 1px solid var(--line);
    background: var(--line);
  }
  .levels button {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 5px;
    padding: 6px 0 7px;
    border: 0;
    border-radius: 0;
    background: #0a0f16;
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 700;
    line-height: 1;
  }
  .levels .average {
    font-size: 15px;
  }
  .levels button:hover {
    background: #121923;
  }
  .levels button[aria-pressed='true'] {
    background: color-mix(in srgb, var(--accent) 22%, #0a0f16);
    box-shadow: inset 0 0 0 1px var(--accent);
    color: var(--gold-bright);
  }
  .team {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding-top: 8px;
  }
  .team button {
    padding: 0;
    border: 0;
    background: none;
    opacity: 0.75;
  }
  .team button:hover {
    opacity: 1;
  }
  .team button[aria-pressed='true'] {
    opacity: 1;
    box-shadow: 0 0 0 2px var(--accent);
  }
</style>
