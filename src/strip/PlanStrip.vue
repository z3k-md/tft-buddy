<script setup lang="ts">
  // The plan strip: the followed plan as a checklist over the game. A champion on the board or bench is in colour with its best copy's stars;
  // one the player lacks is dark. Rust works out who is held (crates/planner/src/strip.rs), and
  // sends an empty strip while the planner is open or no match is on.
  //
  // Mount it in a container as wide as src-tauri/src/strip.rs makes its window for the plan.
  import { useIcons } from '../art';
  import Art from '../planner/Art.vue';
  import { costVar } from '../planner/catalog';
  import type { PlanStrip } from '../planner/types';

  defineProps<{ strip: PlanStrip | null }>();
  const icons = useIcons();
</script>

<template>
  <div class="area" aria-hidden="true">
    <div v-if="strip?.units.length" class="strip">
      <div
        v-for="u in strip.units"
        :key="u.unit_id"
        class="tile"
        :class="{ missing: u.star === null }"
        :style="{ '--c': costVar(u.cost) }"
      >
        <Art :src="icons.unit(u.unit_id, null)" :label="u.name" />
        <span v-if="u.star" class="stars" :class="`s${u.star}`">{{ '★'.repeat(u.star) }}</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
  .area {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
    /* Sizes scale with the window, 106px tall on a 1440-tall game. */
    container-type: size;
    --u: calc(100cqh / 106);
  }

  /* Its sizes add up to HEIGHT, TILE and ENDS in src-tauri/src/strip.rs. */
  .strip {
    position: absolute;
    /* Room for the outline. */
    inset: calc(var(--u) * 2);
    display: flex;
    gap: calc(var(--u) * 7);
    padding: calc(var(--u) * 8);
    background: rgba(12, 17, 24, 0.86);
    border: calc(var(--u) * 2) solid var(--gold-dark);
    box-shadow: 0 0 0 calc(var(--u) * 2) rgba(0, 0, 0, 0.6);
  }

  .tile {
    position: relative;
    flex: 0 1 calc(var(--u) * 82);
    min-width: 0;
    aspect-ratio: 1;
    overflow: hidden;
    border: calc(var(--u) * 3) solid var(--c);
    background: #000;
    font-size: calc(var(--u) * 24);
  }

  .missing {
    border: calc(var(--u) * 3) dashed var(--faint);
  }

  .missing :deep(.art) {
    filter: grayscale(1) brightness(0.45);
  }

  .stars {
    position: absolute;
    inset: auto 0 0;
    background: rgba(0, 0, 0, 0.78);
    text-align: center;
    font-size: calc(var(--u) * 21);
    line-height: 1.15;
  }

  /* Bronze, silver and gold, as the game's own stars. */
  .s1 {
    color: #c98a5a;
  }

  .s2 {
    color: #dfe6ee;
  }

  .s3 {
    color: #f5c945;
  }
</style>
