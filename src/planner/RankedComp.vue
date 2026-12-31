<script setup lang="ts">
  // A ranked comp in a list, led by one of its numbers. A click tries it on the board; Open, which
  // comes with the pointer, makes it a board right away.
  import { computed } from 'vue';
  import type { CatalogIndex } from './catalog';
  import type { ListedComp } from './compList';
  import CompRow from './CompRow.vue';
  import { fmtAvg, fmtCount, grade, type CompSort } from './stats';
  import type { StatsOverview } from './statsTypes';

  const props = defineProps<{
    index: CatalogIndex;
    comp: ListedComp;
    /** What the list is sorted by. */
    sort: CompSort;
    /** What placing average means, when it's not the pack's average. */
    par: number | null;
    searched: ReadonlySet<string>;
    inPlan: ReadonlyMap<string, number>;
    overview: StatsOverview | null;
  }>();
  const emit = defineEmits<{ preview: []; open: [] }>();

  const percent = (rate: number) => `${Math.round(rate * 100)}%`;
  /** The number it leads with: the one they're sorted by, or the average. */
  const lead = computed(() => {
    const by = props.sort === 'count' ? 'avg_place' : props.sort;
    const value = props.comp[by] ?? props.comp.avg_place;
    const than = props.par === null ? props.overview?.pack?.average : { avg_place: props.par };
    return {
      text: by === 'avg_place' ? fmtAvg(value) : percent(value),
      class: grade(by, value, than),
    };
  });
</script>

<template>
  <CompRow
    :index="index"
    :name="comp.name"
    :unit-ids="comp.unit_ids"
    :searched="searched"
    :in-plan="inPlan"
    :note="fmtCount(comp.count, true)"
    :title="`${fmtCount(comp.count)} games`"
    :class="{ thin: comp.thin }"
    @open="emit('preview')"
  >
    <b :class="lead.class">{{ lead.text }}</b>
    <template #end>
      <button class="open" title="Open in a tab" @click.stop="emit('open')">Open</button>
    </template>
  </CompRow>
</template>

<style scoped>
  .thin {
    opacity: 0.5;
  }
  .open {
    height: 20px;
    padding: 0 9px;
    background: none;
    border-color: var(--accent);
    color: var(--accent);
    font-size: var(--fs-caption);
    font-weight: 600;
    line-height: 1;
  }
</style>
