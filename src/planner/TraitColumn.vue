<script setup lang="ts">
  // The plan's traits beside the board, as the game's planner lists them: a hexagon in the tier's
  // colour with the trait's icon, then the count over the next breakpoint ("4/6"). Every trait the
  // plan has: active first, then those one unit short, then the rest. What doesn't fit scrolls,
  // with no scrollbar and a fade at the bottom while there's more. Hovering one lights its units
  // on the board and opens its tooltip; a click pins it (the champion list then shows its units).
  import { ref, watch } from 'vue';
  import TraitIcon from './TraitIcon.vue';
  import { styleVar, type TraitTally } from './tally';
  import { tips } from './tips';
  import { useMoreBelow } from './useMoreBelow';

  const props = defineProps<{
    tallies: readonly TraitTally[];
    pinned: string | null;
  }>();
  const emit = defineEmits<{
    hover: [id: string | null];
    pin: [id: string];
  }>();

  const col = ref<HTMLElement | null>(null);
  const { more, measure } = useMoreBelow(col);
  // Rows coming and going change the scroll height, not the column's own size.
  watch(
    () => props.tallies.length,
    () => requestAnimationFrame(measure)
  );

  function label(t: TraitTally): string {
    return t.next === null ? `${t.count}` : `${t.count}/${t.next}`;
  }

  function enter(t: TraitTally, e: PointerEvent) {
    emit('hover', t.trait.id);
    tips.enter({ kind: 'trait', id: t.trait.id }, e.currentTarget as Element);
  }
</script>

<template>
  <div
    ref="col"
    class="col"
    :class="{ more }"
    @scroll.passive="measure"
    @pointerleave="emit('hover', null)"
  >
    <button
      v-for="t in tallies"
      :key="t.trait.id"
      class="row"
      :class="[`style-${t.style}`, { pinned: pinned === t.trait.id, off: t.tier === 0 }]"
      :style="{ '--c': styleVar(t.style) }"
      :aria-label="`${t.trait.name} ${label(t)}`"
      @pointerenter="enter(t, $event)"
      @pointerleave="tips.leave()"
      @click="emit('pin', t.trait.id)"
    >
      <span class="emblem">
        <span class="hex">
          <svg v-if="t.tier === 0" class="ring" viewBox="0 0 28 32" aria-hidden="true">
            <path d="M14 1.2 26.8 8.6v14.8L14 30.8 1.2 23.4V8.6z" />
          </svg>
          <TraitIcon :id="t.trait.id" :icon="t.trait.icon" />
        </span>
        <span v-if="t.bonus" class="plus" title="Points from emblems">+{{ t.bonus }}</span>
      </span>
      <span class="count" :class="{ long: label(t).length > 4 }"
        ><b>{{ t.count }}</b
        ><span v-if="t.next !== null" class="next">/{{ t.next }}</span></span
      >
    </button>
  </div>
</template>

<style scoped>
  .col {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: 74px;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: none;
  }

  .col::-webkit-scrollbar {
    display: none;
  }

  .col.more {
    mask-image: linear-gradient(180deg, #000 calc(100% - 36px), transparent);
  }

  .row {
    --c: transparent;
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 38px;
    padding: 0 0 0 1px;
    border: 1px solid transparent;
    border-radius: 2px;
    background: transparent;
    color: var(--text);
    cursor: pointer;
  }

  .row:hover {
    background: rgba(255, 255, 255, 0.05);
  }

  .row.pinned {
    border-color: color-mix(in srgb, var(--accent) 50%, transparent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }

  /* Holds the hex and, outside its clip, the +1 pip on its top-right corner. */
  .emblem {
    position: relative;
    flex: none;
    display: flex;
  }

  .hex {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 36px;
    clip-path: var(--hex-clip);
    background: var(--c);
  }

  .hex img {
    width: 20px;
    height: 20px;
    object-fit: contain;
  }

  .row:not(.off) .hex img {
    filter: brightness(0) opacity(0.85);
  }

  /* An inactive trait: an empty hex, outlined. */
  .ring {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    fill: none;
    stroke: rgba(240, 230, 210, 0.3);
    stroke-width: 1.4;
    stroke-linejoin: round;
  }

  .off .hex img {
    position: relative;
    opacity: 0.7;
  }

  .row.off:hover .ring {
    stroke: rgba(240, 230, 210, 0.5);
  }

  /* Emblem points: a gold pip off the hex's corner, so it never reads as part of the icon. */
  .plus {
    position: absolute;
    top: -3px;
    right: -7px;
    padding: 1px 2px;
    border: 1px solid #0b0f14;
    border-radius: 2px;
    background: var(--accent);
    font-size: 11px;
    font-weight: 800;
    line-height: 1;
    color: #0b0f14;
  }

  .count {
    font-size: var(--fs-title);
    white-space: nowrap;
  }

  /* "10/13" in the width of "7/10". */
  .count.long {
    font-size: var(--fs-caption);
  }

  .count b {
    font-weight: 700;
  }

  .off .count b {
    color: var(--muted);
  }

  .next {
    color: var(--muted);
  }
</style>
