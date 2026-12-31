<script setup lang="ts">
  // The plan strip: the lit plans as checklists over the game, a row each. With two, a row has its
  // plan's colour, its flag and how many of its champions the player has. A champion on the board or
  // bench is in colour with its best copy's stars; one the player lacks is dark. One ticked off is
  // behind a check: the shop no longer marks it. Rust works out who is held
  // (crates/planner/src/strip.rs), and sends an empty strip while the planner is open or no match is
  // on.
  //
  // Mount it in a container as wide as src-tauri/src/windows/strip.rs makes its window for the plans.
  import { computed } from 'vue';
  import { useIcons } from '../art';
  import Art from '../ui/Art.vue';
  import { costVar } from '../planner/catalog';
  import type { PlanStrip, StripRow, StripUnit } from '../planner/contract/types';

  const props = defineProps<{ strip: PlanStrip | null }>();
  const emit = defineEmits<{ press: [event: PointerEvent, unit: StripUnit] }>();
  const icons = useIcons();

  const rows = computed(() => props.strip?.rows ?? []);
  const held = (row: StripRow) => row.units.filter((u) => u.star !== null).length;
</script>

<template>
  <div v-if="rows.length" class="area" aria-hidden="true" :style="{ '--rows': rows.length }">
    <div
      v-for="row in rows"
      :key="row.flag ?? ''"
      class="row"
      :class="{ flagged: row.flag }"
      :style="row.flag && { '--flag': `var(--flag-${row.flag})` }"
    >
      <div v-if="row.flag" class="flag">
        <!-- As its tab's: a pennant. -->
        <svg viewBox="0 0 12 16"><path d="M1 1h10v13.4l-5-3.6-5 3.6z" /></svg>
        <span>{{ held(row) }}/{{ row.units.length }}</span>
      </div>
      <div
        v-for="u in row.units"
        :key="u.unit_id"
        class="tile"
        :class="{ missing: u.star === null }"
        :style="{ '--c': costVar(u.cost) }"
        @pointerdown.left="emit('press', $event, u)"
      >
        <Art :src="icons.unit(u.unit_id, null)" :label="u.name" />
        <span v-if="u.done" class="done">
          <svg viewBox="0 0 20 20"><path d="M4.2 10.4l4.1 4.1L16 6" /></svg>
        </span>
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
    /* Sizes scale with the window: on a 1440-tall game a row is 106px tall, 4px from the next. */
    container-type: size;
  }

  /* Its sizes add up to ROW, GAP, TILE, FLAG and ENDS in src-tauri/src/windows/strip.rs. */
  .row {
    --u: calc(100cqh / (110 * var(--rows) - 4));
    /* Room for the outline. */
    margin: calc(var(--u) * 2);
    height: calc(var(--u) * 102);
    display: flex;
    gap: calc(var(--u) * 7);
    padding: calc(var(--u) * 8);
    background: rgba(12, 17, 24, 0.86);
    border: calc(var(--u) * 2) solid var(--gold-dark);
    box-shadow: 0 0 0 calc(var(--u) * 2) rgba(0, 0, 0, 0.6);
  }

  /* The margins between them collapse into this one: both outlines and the gap. */
  .row + .row {
    margin-top: calc(var(--u) * 8);
  }

  .flagged {
    border-color: var(--flag);
  }

  .flag {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: calc(var(--u) * 6);
    width: calc(var(--u) * 57);
    margin: calc(var(--u) * -8) 0 calc(var(--u) * -8) calc(var(--u) * -8);
    background: color-mix(in srgb, var(--flag) 22%, transparent);
    font-size: calc(var(--u) * 21);
    font-weight: 700;
    line-height: 1;
  }

  .flag svg {
    width: calc(var(--u) * 24);
    fill: var(--flag);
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
    cursor: pointer;
    pointer-events: auto;
  }

  .tile:hover::after {
    content: '';
    position: absolute;
    inset: 0;
    background: rgba(255, 255, 255, 0.14);
  }

  .missing {
    border: calc(var(--u) * 3) dashed var(--faint);
  }

  .missing :deep(.art) {
    filter: grayscale(1) brightness(0.45);
  }

  .done {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(6, 30, 36, 0.62);
  }

  /* Clear of the stars. */
  .done svg {
    width: 62%;
    margin-bottom: 16%;
    fill: none;
    stroke: var(--text);
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
    filter: drop-shadow(0 0 2px #000);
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
