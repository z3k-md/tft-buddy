<script setup lang="ts">
  // Shop marks (docs/planner.md): a gold frame around each shop card whose champion is
  // in the active plan, with a small flag on its top-right corner. With two plans lit, the frame has
  // the colour of the plan that wants the card, or half of each's, and the card has a flag for each
  // beside the corner, where its 2★ box sits (ticks/TicksView.vue). The frame sits outside the card's edge and the flags cover only the
  // top of the portrait, never the name or cost; a "?" in place of the check says only one of the
  // card's variants is planned (an Akali).
  // Rust holds marks through shaky reads (planner::shop, MarkHold), so a mark only appears and
  // disappears when the card does.
  // Each payload replaces the last whole, and marks are dropped once the clock passes
  // `expires_ms` (a stalled feed shows nothing rather than an old shop).
  //
  // Mount it in a container covering the game window's client area: rects are fractions of it.
  import { computed, onBeforeUnmount, ref, watch } from 'vue';
  import type { ShopMark, ShopMarks } from '../planner/types';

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

  /** The mark's flags, from the right: each its colours and how far it is from the corner. */
  function flags(m: ShopMark) {
    if (!m.flags.length) return [{ key: 'gold', style: {} }];
    const corner = m.unit_id ? 84 : 8;
    return [...m.flags].reverse().map((color, i) => ({
      key: color,
      style: { '--flag': `var(--flag-${color})`, '--from': corner + i * 34 },
    }));
  }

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
      <span class="edge" :class="{ colored: m.flags.length }" :style="sides(m)" />
      <span
        v-for="f in flags(m)"
        :key="f.key"
        class="flag"
        :class="{ colored: m.flags.length }"
        :style="f.style"
      >
        <span v-if="m.ambiguous" class="q">?</span>
        <svg v-else viewBox="0 0 16 16"><path d="M3.5 8.5l3 3 6-7" /></svg>
      </span>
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

  /* The frame hugs the card from outside: its inner edge is the card's edge. */
  .edge {
    position: absolute;
    inset: calc(var(--u) * -7);
    bottom: max(calc(var(--u) * -7), calc(var(--below) * -1));
    /* Hextech gold, lit from the top left, with black hairlines either side and no glow. */
    border: calc(var(--u) * 5) solid var(--accent);
    border-image: linear-gradient(
        160deg,
        var(--gold-bright),
        var(--accent) 40%,
        var(--gold-dark) 70%,
        var(--accent)
      )
      1;
    box-shadow:
      0 0 0 calc(var(--u) * 2) rgba(0, 0, 0, 0.8),
      0 calc(var(--u) * 3) calc(var(--u) * 10) rgba(0, 0, 0, 0.6);
  }

  .edge.colored {
    border-image: linear-gradient(90deg, var(--left) 50%, var(--right) 50%) 1;
  }

  .edge::before {
    /* A dark hairline between the card and the frame, so the frame reads on any card art. */
    content: '';
    position: absolute;
    inset: 0;
    box-shadow: inset 0 0 0 calc(var(--u) * 2) rgba(0, 0, 0, 0.55);
  }

  /* A pennant hanging from the frame's top edge at the card's right corner. */
  .flag {
    position: absolute;
    top: calc(var(--u) * -7);
    right: calc(var(--u) * var(--from, 8));
    width: calc(var(--u) * 30);
    height: calc(var(--u) * 40);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding-top: calc(var(--u) * 6);
    background: linear-gradient(180deg, var(--gold-bright), var(--accent) 55%, var(--gold-dark));
    clip-path: polygon(0 0, 100% 0, 100% 100%, 50% 78%, 0 100%);
    filter: drop-shadow(0 calc(var(--u) * 2) calc(var(--u) * 3) rgba(0, 0, 0, 0.7));
  }

  .flag.colored {
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--flag) 60%, #fff),
      var(--flag) 45%,
      color-mix(in srgb, var(--flag) 65%, #000)
    );
  }

  .flag svg {
    width: calc(var(--u) * 20);
    height: calc(var(--u) * 20);
    fill: none;
    stroke: var(--accent-ink);
    stroke-width: 2.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .flag .q {
    color: var(--accent-ink);
    font-size: calc(var(--u) * 20);
    font-weight: 800;
    line-height: 1;
  }
</style>
