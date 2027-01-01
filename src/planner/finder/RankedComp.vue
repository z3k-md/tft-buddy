<script setup lang="ts">
  // A ranked comp in a list, led by one of its numbers. A click opens it as a board.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import type { ListedComp } from './listedComp';
  import CompRow from './CompRow.vue';
  import { fmtAvg, fmtCount, fmtGames, fmtShare } from '../../ui/numbers';
  import { grade } from '../grade';
  import type { CompSort } from '../comps';
  import type { StatsOverview } from '../../contract';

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
  const emit = defineEmits<{ open: [] }>();

  /** The board that's up has its champions. */
  const open = computed(() => {
    const { comp, inPlan } = props;
    return comp.unit_ids.length === inPlan.size && comp.unit_ids.every((id) => inPlan.has(id));
  });
  /** The number it leads with: the one they're sorted by, or the average. */
  const lead = computed(() => {
    const by = props.sort === 'count' ? 'avg_place' : props.sort;
    // They're only sorted by what they have.
    const value = props.comp[by]!;
    const than = props.par === null ? props.overview?.pack?.average : { avg_place: props.par };
    return {
      text: by === 'avg_place' ? fmtAvg(value) : fmtShare(value),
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
    :note="open ? 'Open' : fmtCount(comp.count, true)"
    :says="fmtGames(comp.count)"
    :class="{ thin: comp.thin }"
    @open="emit('open')"
  >
    <b :class="lead.class">{{ lead.text }}</b>
  </CompRow>
</template>

<style scoped>
  .thin {
    opacity: 0.5;
  }
</style>
