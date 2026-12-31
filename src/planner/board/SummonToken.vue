<script setup lang="ts">
  // A summon on the board, in its trait's tier colour so that it grows as the trait does (Rock's
  // Infernal Idol). An instrument (Beach Pop's Maracas and Pan Flute) is sea blue, as is its reach.
  import { computed } from 'vue';
  import Art from '../../ui/Art.vue';
  import type { CatalogIndex } from '../catalog';
  import { bundledArt, useIcons } from '../../art';
  import type { TraitTally } from '../tally';
  import { styleVar } from '../../ui/colours';
  import { tips } from '../tips/tips';

  const props = defineProps<{
    index: CatalogIndex;
    id: string;
    tallies: readonly TraitTally[];
    /** Something is dragged: no tooltips. */
    dragging: boolean;
  }>();

  const icons = useIcons();
  const summon = computed(() => props.index.summon(props.id));
  const name = computed(() => summon.value?.name ?? props.id);
  const src = computed(() => {
    const own = bundledArt(props.id);
    return own ?? (summon.value ? icons.trait(summon.value.trait_id, summon.value.icon) : null);
  });
  const frame = computed(() => {
    const tally = props.tallies.find((t) => t.trait.id === summon.value?.trait_id);
    return styleVar(tally?.style ?? 0);
  });

  /** Its trait's: what each tier adds, the reached ones lit. Instruments go without one. */
  function enter(e: PointerEvent) {
    if (!summon.value || summon.value.empowers_adjacent || props.dragging) return;
    tips.enter({ kind: 'trait', id: summon.value.trait_id }, e.currentTarget as Element);
  }
</script>

<template>
  <div
    class="unit summon"
    :class="{ instrument: summon?.empowers_adjacent }"
    :style="frame && { '--c': frame }"
    @pointerenter="enter"
    @pointerleave="tips.leave()"
  >
    <div class="frame hex-frame">
      <div class="portrait hex-face">
        <Art :src="src" :label="name" />
        <div v-if="!summon?.empowers_adjacent" class="foot">
          <span class="name">{{ name }}</span>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped src="./token.css"></style>
<style scoped>
  /* Stone before its trait has a tier. */
  .summon {
    --c: #8a8378;
  }

  .instrument .frame {
    background: linear-gradient(160deg, #7dd3fc, #0e7490);
  }

  /* Its trait's glyph, small in the middle. */
  .instrument .portrait {
    display: grid;
    place-items: center;
    background: radial-gradient(circle at 50% 45%, #12324a, #081521);
  }

  .instrument .portrait :deep(.art) {
    width: 56%;
    height: 56%;
    transform: none;
    object-fit: contain;
  }
</style>
