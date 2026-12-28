<script setup lang="ts">
  // The comps a search finds, under its champions: saved plans, then the stats pack's comps, each
  // a compact row. A click opens a plan or adds a copy of a comp; renaming and deleting are the
  // Comps library's. Nothing here is positioned: ResultList
  // scrolls the lit row into view by its offset in the list.
  import { computed } from 'vue';
  import Art from './Art.vue';
  import { costVar, type CatalogIndex } from './catalog';
  import { fmtAvg, fmtCount, grade, lineupUnits, pickLineup, planFaces } from './stats';
  import { useIcons } from '../art';
  import type { FoundComps } from './useSearch';

  const props = defineProps<{
    index: CatalogIndex;
    comps: FoundComps;
    activeId: string;
    /** The lit row, counted through both sections; out of range lights none. */
    cursor: number;
  }>();
  const emit = defineEmits<{
    hover: [i: number];
    open: [i: number];
  }>();
  const icons = useIcons();

  const saved = computed(() =>
    props.comps.saved.map((plan) => ({ plan, ...planFaces(props.index, plan) }))
  );
  const meta = computed(() =>
    props.comps.meta.map((comp) => {
      const lineup = pickLineup(comp);
      return {
        comp,
        units: lineupUnits(props.index, lineup?.unit_ids ?? [], comp.carries),
      };
    })
  );
</script>

<template>
  <section v-if="saved.length" aria-label="My comps">
    <h2>
      My comps <span>{{ saved.length }}</span>
    </h2>
    <button
      v-for="({ plan, faces, more }, i) in saved"
      :key="plan.id"
      class="comp"
      :class="{ active: plan.id === activeId }"
      :aria-current="i === cursor"
      :aria-label="'Open ' + plan.name"
      @pointermove="emit('hover', i)"
      @click="emit('open', i)"
    >
      <span class="top">
        <span class="name">{{ plan.name }}</span>
        <span v-if="plan.id === activeId" class="active-label">Active</span>
      </span>
      <span class="faces">
        <span
          v-for="u in faces"
          :key="u.id"
          class="face"
          :style="{ '--c': costVar(u.cost) }"
          :title="u.name"
        >
          <Art :src="icons.unit(u.id, u.icon)" :label="u.name" />
        </span>
        <span v-if="more > 0" class="aside">+{{ more }}</span>
      </span>
    </button>
  </section>
  <section v-if="meta.length" aria-label="Meta">
    <h2>
      Meta <span>{{ meta.length }}</span>
    </h2>
    <button
      v-for="({ comp, units }, i) in meta"
      :key="comp.key"
      class="comp"
      :aria-current="saved.length + i === cursor"
      :aria-label="`Add ${comp.name} as a new board`"
      @pointermove="emit('hover', saved.length + i)"
      @click="emit('open', saved.length + i)"
    >
      <span class="top">
        <span class="name">{{ comp.name }}</span>
        <span :class="grade('top4_rate', comp.top4_rate)" title="Top 4"
          >{{ Math.round(comp.top4_rate * 100) }}%</span
        >
        <b
          :class="grade('avg_place', comp.avg_place)"
          :title="`Average placement on ${fmtCount(comp.count)} boards`"
          >{{ fmtAvg(comp.avg_place) }}</b
        >
      </span>
      <span class="faces">
        <span
          v-for="u in units"
          :key="u.id"
          class="face"
          :class="{ carry: u.carry }"
          :style="{ '--c': costVar(u.unit?.cost ?? 1) }"
          :title="u.unit?.name ?? u.id"
        >
          <Art :src="icons.unit(u.id, u.unit?.icon ?? null)" :label="u.unit?.name ?? u.id" />
        </span>
      </span>
    </button>
  </section>
</template>

<style scoped>
  section {
    padding-top: 16px;
  }

  section:last-child {
    padding-bottom: 12px;
  }

  h2 {
    display: flex;
    align-items: center;
    gap: 9px;
    margin: 0 4px 8px;
    color: var(--text);
    font-size: var(--fs-small);
  }

  h2 span {
    padding: 1px 6px;
    border-radius: var(--radius);
    background: var(--accent-dim);
    color: var(--accent);
    font:
      600 var(--fs-caption) 'Segoe UI',
      sans-serif;
    letter-spacing: 0;
  }

  .comp {
    display: block;
    width: 100%;
    height: auto;
    margin-bottom: 6px;
    padding: 6px 10px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--raised);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .comp.active {
    border-color: #398e84;
    background: linear-gradient(110deg, #143334, #16262e);
    box-shadow: inset 3px 0 #5addc5;
  }

  .comp[aria-current='true'] {
    border-color: var(--accent);
  }

  .comp[aria-current='true']:not(.active) {
    background: rgba(255, 255, 255, 0.06);
  }

  .top,
  .faces {
    display: flex;
    align-items: center;
  }

  .top {
    gap: 9px;
    margin-bottom: 5px;
    line-height: 20px;
    font-variant-numeric: tabular-nums;
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }

  .aside,
  .active-label,
  kbd {
    color: var(--muted);
    font-family: inherit;
    font-size: var(--fs-caption);
    white-space: nowrap;
  }

  .active-label {
    color: #72e4d4;
    font-weight: 600;
  }

  kbd {
    padding: 0 5px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }

  .faces {
    gap: 4px;
    height: 26px;
  }

  .face {
    width: 26px;
    height: 26px;
    overflow: hidden;
    border: 1.5px solid var(--c);
    border-radius: var(--radius);
  }

  .face.carry {
    box-shadow: 0 0 0 1.5px var(--gold-bright);
  }
</style>
