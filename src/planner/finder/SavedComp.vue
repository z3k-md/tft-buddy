<script setup lang="ts">
  // One of the player's saved boards in a list, led by its star. A click opens it.
  import type { CatalogIndex } from '../catalog';
  import CompRow from './CompRow.vue';
  import Glyph from '../../ui/Glyph.vue';
  import { plural } from '../../ui/numbers';
  import { planFaces } from '../plans';
  import type { PlanSummary } from '../../contract';

  defineProps<{
    index: CatalogIndex;
    board: PlanSummary;
    searched: ReadonlySet<string>;
    inPlan: ReadonlyMap<string, number>;
    activeId: string;
  }>();
  const emit = defineEmits<{ open: [] }>();
</script>

<template>
  <CompRow
    :index="index"
    :name="board.name"
    :unit-ids="planFaces(index, board)"
    :searched="searched"
    :in-plan="inPlan"
    :note="
      board.id === activeId
        ? 'Open'
        : `${board.unit_ids.length} ${plural(board.unit_ids.length, 'unit')}`
    "
    @open="emit('open')"
  >
    <Glyph name="star" class="star" />
    <template v-if="$slots.end" #end><slot name="end" /></template>
  </CompRow>
</template>

<style scoped>
  .star {
    width: 17px;
    height: 17px;
    color: var(--accent);
  }
</style>
