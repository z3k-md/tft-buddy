<script setup lang="ts">
  // Shop marks (docs/planner.md): a gold frame around each shop card whose champion is in the
  // active plan. With two plans lit, the frame has the colour of the plan that wants the card, or
  // half of each's. It sits in the gap round the card, so two cards side by side each show their
  // own, and nothing on the card is covered but by its 2★ box (ticks/TicksView.vue).
  // Rust holds marks through shaky reads (planner::shop, MarkHold), so a mark only appears and
  // disappears when the card does.
  // Each payload replaces the last whole, and marks are dropped once the clock passes
  // `expires_ms` (a stalled feed shows nothing rather than an old shop).
  //
  // Mount it in a container covering the game window's client area: rects are fractions of it.
  import { computed, onBeforeUnmount, ref, watch } from 'vue';
  import type { ShopMark, ShopMarks } from '../planner/contract/types';

  const props = defineProps<{
    marks: ShopMarks | null;
  }>();

  const expired = ref(false);
  let timer = 0;

  watch(
    () => props.marks,
    (m) => {
      clearTimeout(timer);
      if (!m) return;
      const left = m.expires_ms - Date.now();
      expired.value = left < 0;
      if (left >= 0) timer = window.setTimeout(() => (expired.value = true), left + 1);
    },
    { immediate: true }
  );
  onBeforeUnmount(() => clearTimeout(timer));

  const shown = computed(() => (props.marks && !expired.value ? props.marks.marks : []));

  /** The frame's colours, left and right, when two plans are lit. */
  function sides({ flags: [first, last = first] }: ShopMark) {
    return first && { '--left': `var(--flag-${first})`, '--right': `var(--flag-${last})` };
  }

  function frame(r: { x: number; y: number; w: number; h: number }) {
    return {
      left: `${r.x * 100}%`,
      top: `${r.y * 100}%`,
      width: `${r.w * 100}%`,
      height: `${r.h * 100}%`,
      // The room under the card: the shop sits on the window's bottom edge, so the frame's
      // bottom side moves up into the card rather than off screen.
      '--below': `${Math.max(0, 1 - r.y - r.h) * 100}cqh`,
    };
  }
</script>

<template>
  <div class="shop-marks" aria-hidden="true">
    <div v-for="m in shown" :key="m.index" class="mark" :style="frame(m.rect)">
      <span
        class="edge"
        :class="{ colored: m.flags.length, shared: m.flags.length > 1 }"
        :style="sides(m)"
      />
    </div>
  </div>
</template>

<style scoped>
  .shop-marks {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
    /* Sizes scale with the game window: one --u is 1px at 1440 tall. */
    container-type: size;
    --u: calc(100cqh / 1440);
  }

  /* No fade: a mark is there the moment its card is read. */
  .mark {
    position: absolute;
  }

  /* The frame hugs the card from outside. Cards are 12px apart, so its 4px and the neighbour's fit
     between them, with a black hairline to tell them apart. */
  .edge {
    position: absolute;
    inset: calc(var(--u) * -5);
    bottom: max(calc(var(--u) * -5), calc(var(--below) * -1));
    /* Hextech gold, lit from the top left, with black hairlines either side and no glow. */
    border: calc(var(--u) * 4) solid var(--accent);
    border-image: linear-gradient(
        160deg,
        var(--gold-bright),
        var(--accent) 40%,
        var(--gold-dark) 70%,
        var(--accent)
      )
      1;
    box-shadow: 0 0 0 calc(var(--u) * 2) rgba(0, 0, 0, 0.8);
  }

  .edge.colored {
    border-color: var(--left);
    border-image: none;
  }

  .edge.shared {
    border-image: linear-gradient(90deg, var(--left) 50%, var(--right) 50%) 1;
  }

  .edge::before {
    /* A dark hairline between the card and the frame, so the frame reads on any card art. */
    content: '';
    position: absolute;
    inset: 0;
    box-shadow: inset 0 0 0 calc(var(--u) * 2) rgba(0, 0, 0, 0.55);
  }
</style>
