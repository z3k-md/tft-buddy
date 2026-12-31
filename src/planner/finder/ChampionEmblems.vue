<script setup lang="ts">
  // The emblems that do most for the champion searched alone. A click puts one on the board, a
  // right-click takes it off, and Ctrl and a click searches for it.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import DeltaCell from './DeltaCell.vue';
  import Face from '../parts/Face.vue';
  import type { Finder } from './finder';
  import SectionHead from '../../ui/SectionHead.vue';
  import type { Shown } from './shown';
  import type { OverviewPack } from '../../contract';
  import { itemTerm, unitsOf } from '../terms';
  import { tips } from '../../ui/tips';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    finder: Shown<Finder>;
    pack: OverviewPack | null;
    actions: PlanActions;
  }>();
  const emit = defineEmits<{ light: [traitId: string | null] }>();
  const { question, hit, toggle } = props.finder;

  const SHOWN = 3;
  const emblems = computed(() => {
    const [unit, ...more] = unitsOf(question.value);
    if (!unit || more.length || hit.value?.comp) return [];
    const all = (props.pack?.emblems ?? []).flatMap(({ item_id: id, holders }) => {
      const on = holders.find((h) => h.unit_id === unit.id);
      const trait = props.index.item(id)?.grants_trait;
      return on && trait ? [{ id, trait, delta: on.delta, games: on.count }] : [];
    });
    return all.sort((a, b) => a.delta - b.delta).slice(0, SHOWN);
  });
</script>

<template>
  <template v-if="emblems.length">
    <SectionHead title="Emblems" />
    <div class="cells emblems" @pointerleave="emit('light', null)">
      <DeltaCell
        v-for="e in emblems"
        :key="e.id"
        :delta="e.delta"
        :games="e.games"
        :aria-label="`Add one ${index.nameOf(e.id)}`"
        @pointerenter="
          emit('light', e.trait);
          tips.enter({ kind: 'item', id: e.id, games: e.games }, $event.currentTarget as Element);
        "
        @pointerleave="tips.leave()"
        @click="
          $event.ctrlKey || $event.metaKey
            ? toggle(itemTerm(index, e.id))
            : actions.adjustEmblem(e.trait, true)
        "
        @contextmenu.prevent="actions.adjustEmblem(e.trait, false)"
      >
        <Face :id="e.id" :index="index" />
      </DeltaCell>
    </div>
  </template>
</template>

<style scoped>
  .cells {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
    padding-top: 8px;
  }
  /* The whole cell opens the emblem's tooltip. */
  .cells .face {
    pointer-events: none;
  }
</style>
