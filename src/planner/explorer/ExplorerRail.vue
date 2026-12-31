<script setup lang="ts">
  // What Explorer counts: its filters, the final levels, and the planner's champions to filter by.
  import { computed, ref, watch } from 'vue';
  import Average from '../parts/Average.vue';
  import type { CatalogIndex } from '../catalog';
  import type { Explorer } from './explorer';
  import { MAX_FILTERS, unitsAlone } from './explorer';
  import ExplorerFilter from './ExplorerFilter.vue';
  import Face from '../parts/Face.vue';
  import { covers, LEVELS } from '../levels';
  import type { PlanView } from '../planView';
  import SectionHead from '../../ui/SectionHead.vue';
  import { fmtCount } from '../stats';

  const props = defineProps<{
    index: CatalogIndex;
    explorer: Explorer;
    plan: PlanView;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{ search: [] }>();
  const { filters, levels, table, pickLevel, clear } = props.explorer;
  const { toggleUnit, addUnits, withUnits } = props.explorer;

  const team = computed(() => [...props.plan.copies.keys()].filter((id) => props.index.unit(id)));
  const wanted = computed(() => new Set(unitsAlone(filters.value)));
  /** Whether there's room for all of them. */
  const room = computed(() => !!withUnits(team.value));

  /** What was just added is in sight, however many there are. */
  const list = ref<HTMLElement | null>(null);
  watch(
    filters,
    (now, last) => {
      const at = now.findLastIndex((f, i) => f.any.length > (last[i]?.any.length ?? 0));
      if (now.length >= last.length) list.value?.children[at]?.scrollIntoView({ block: 'nearest' });
    },
    { flush: 'post' }
  );
</script>

<template>
  <aside class="rail">
    <SectionHead :title="filters.length ? `Filters · ${filters.length}/${MAX_FILTERS}` : 'Filters'">
      <button v-if="filters.length || levels" class="link" @click="clear">Clear</button>
    </SectionHead>
    <div ref="list" class="filters">
      <ExplorerFilter
        v-for="(filter, at) in filters"
        :key="at"
        :index="index"
        :explorer="explorer"
        :filter="filter"
        :at="at"
        :style-at="styleAt"
        @or="emit('search')"
      />
      <p v-if="!filters.length" class="muted">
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
          :disabled="!wanted.has(id) && !withUnits([id])"
          :aria-label="`Filter by ${index.nameOf(id)}`"
          @click="toggleUnit(id)"
        >
          <Face :id="id" :index="index" />
        </button>
      </div>
    </template>
  </aside>
</template>

<style scoped>
  .rail {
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
    display: flex;
    flex: 0 1 auto;
    flex-direction: column;
    gap: 6px;
    min-height: 40px;
    padding-top: 8px;
    /* The scrollbar is beside them, not over them. */
    margin-right: -8px;
    padding-right: 8px;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--gold-dark) transparent;
  }
  .filters > * {
    flex: none;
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
