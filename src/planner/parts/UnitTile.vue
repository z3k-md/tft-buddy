<script setup lang="ts">
  // A champion as the game planner shows it: its art over a strip of its traits, those it would
  // take to their next breakpoint in gold. A click adds it to the board, a right-click takes one
  // off, Ctrl and a click searches for it, and it can be dragged to a hex.
  import { computed } from 'vue';
  import Art from '../../ui/Art.vue';
  import { costVar, type CatalogIndex } from '../catalog';
  import Lock from '../../ui/Lock.vue';
  import { rosterDrag } from './rosterDrag';
  import { tips } from '../../ui/tips';
  import { MAX_COPIES, type CatalogUnit, type Hex } from '../contract/types';
  import { useUnitDrag } from './useUnitDrag';
  import { useIcons } from '../../art';

  const props = defineProps<{
    index: CatalogIndex;
    unit: CatalogUnit;
    name: string;
    /** Copies on the board. */
    copies: number;
    /** The traits one more champion takes to a breakpoint. */
    steps: ReadonlyMap<string, number>;
  }>();
  const emit = defineEmits<{
    add: [hex: Hex | null];
    remove: [];
    ask: [];
  }>();

  const full = computed(() => props.copies >= MAX_COPIES);
  const drag = useUnitDrag(
    () => props.unit.id,
    () => !full.value,
    (hex) => emit('add', hex)
  );
  function click(e: MouseEvent) {
    if (!drag.clicked()) return;
    if (e.ctrlKey || e.metaKey) emit('ask');
    else emit('add', null);
  }

  const icons = useIcons();
  const traits = computed(() =>
    props.unit.traits.flatMap((id) => {
      const src = icons.trait(id, props.index.trait(id)?.icon ?? null);
      return src ? [{ id, src, step: !props.copies && props.steps.has(id) }] : [];
    })
  );

  /** Beside the whole list, so it never covers the champions next to this one. */
  function tip(e: PointerEvent) {
    const tile = e.currentTarget as Element;
    const target = { kind: 'unit', id: props.unit.id, build: true } as const;
    if (!rosterDrag.state.value) tips.enter(target, tile, false, tile.closest('.roster'));
  }

  /** A 7-cost's rim turns only while its tile is near the view: a skipped tile isn't drawn, but its
   * running animation would still wake the page every frame. */
  function onDrawn(e: ContentVisibilityAutoStateChangeEvent) {
    const tile = e.currentTarget as Element;
    tile.toggleAttribute('data-drawn', !e.skipped);
    // A skipped tile isn't restyled either, so its rim is stopped by hand.
    for (const a of tile.getAnimations({ subtree: true })) {
      if (!(a instanceof CSSAnimation)) continue;
      if (e.skipped) a.pause();
      else a.play();
    }
  }
</script>

<template>
  <button
    class="tile"
    :class="{ in: copies, full, prismatic: unit.cost === 7 }"
    :style="{ '--c': costVar(unit.cost) }"
    :aria-label="unit.name"
    :aria-pressed="!!copies"
    v-on="drag.presses"
    @click="click"
    @contextmenu.prevent="emit('remove')"
    @pointerenter="tip"
    @pointerleave="tips.leave()"
    @contentvisibilityautostatechange="unit.cost === 7 && onDrawn($event)"
  >
    <span class="face">
      <span class="face-art"><Art :src="icons.unit(unit.id, unit.icon)" :label="unit.name" /></span>
      <span class="face-traits" aria-hidden="true">
        <img
          v-for="t in traits"
          :key="t.id"
          :class="{ step: t.step }"
          :src="t.src"
          alt=""
          draggable="false"
        />
      </span>
      <span v-if="index.unlockable.has(unit.id)" class="locked"><Lock /></span>
      <span v-if="copies" class="have">
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M3.5 8.5l3 3 6-7" />
        </svg>
        <b v-if="copies > 1">×{{ copies }}</b>
      </span>
    </span>
    <span class="tile-name">{{ name }}</span>
  </button>
</template>

<style scoped>
  .tile {
    --c: var(--cost-1);
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 4px;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
    /* Only the tiles near the view are drawn (onDrawn stops the rest's rims): the whole roster in
       the page made every frame of a drag dearer. The size stands in for a tile not drawn yet;
       the margin leaves room for the outline and the hover lift. */
    content-visibility: auto;
    contain-intrinsic-size: auto 94px auto 123px;
    overflow-clip-margin: 4px;
  }

  /* The game planner's card: the art over a dark strip of the unit's trait icons. */
  .face {
    position: relative;
    display: flex;
    flex-direction: column;
    aspect-ratio: 10 / 11;
    border-radius: 0;
    overflow: hidden;
    background: #0b1017;
    transition: transform 80ms;
  }

  .face-art {
    flex: 1;
    min-height: 0;
  }

  .face-art :deep(.art) {
    object-position: center 20%;
  }

  .face-traits {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 21%;
    padding: 0 4px 2px;
    background: #0d1216;
  }

  .face-traits img {
    width: 18px;
    height: 18px;
    object-fit: contain;
    filter: brightness(0) invert(0.85);
    opacity: 0.75;
  }

  .face-traits .step {
    filter: brightness(0) invert(0.86) sepia(0.7) saturate(2.6) hue-rotate(-4deg);
    opacity: 1;
  }

  .face::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow:
      inset 0 0 0 2px var(--c),
      inset 0 0 0 3px rgba(0, 0, 0, 0.6);
  }

  .tile:hover .face {
    transform: translateY(-1px);
  }

  /* A 7-cost, as the game draws it: a rainbow rim round a deep indigo band, over an indigo to
     violet trait strip. */
  .tile.prismatic .face::before {
    content: '';
    position: absolute;
    inset: 2px;
    z-index: 1;
    box-shadow: inset 0 0 0 2px #26198a;
    pointer-events: none;
  }

  .tile.prismatic .face::after,
  .tile.prismatic:hover .face::after {
    z-index: 1;
    padding: 2px;
    box-shadow: none;
    background: var(--prismatic);
    mask:
      linear-gradient(#000 0 0) content-box exclude,
      linear-gradient(#000 0 0);
  }

  .tile.prismatic[data-drawn] .face::after {
    animation: var(--prism-motion);
  }

  .tile.prismatic:hover .face::after {
    filter: brightness(1.25);
  }

  .tile.prismatic .face-traits {
    background: linear-gradient(90deg, #1b2790, #33208f 55%, #55279f);
  }

  .tile:hover .face::after {
    box-shadow:
      inset 0 0 0 2px var(--c),
      inset 0 0 0 4px rgba(240, 230, 210, 0.35);
  }

  .tile-name {
    font-size: var(--fs-caption);
    font-weight: 700;
    letter-spacing: -0.01em;
    color: color-mix(in srgb, var(--text) 88%, transparent);
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tile:hover .tile-name {
    color: var(--text);
  }

  /* On the team: a thick ring, a check badge and the name, in a colour no cost uses. The ring is
     half outside the card, so it covers little of the art. */
  .tile.in .face::after {
    box-shadow:
      inset 0 0 0 2px var(--picked),
      inset 0 0 0 4px rgba(0, 0, 0, 0.75);
  }

  .tile.in .face {
    outline: 2px solid var(--picked);
  }

  .tile.in .tile-name {
    color: var(--picked);
    font-weight: 700;
  }

  /* An unlockable champion: a padlock in the portrait's top-left corner. */
  .locked {
    position: absolute;
    left: 0;
    top: 0;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    background: rgba(11, 16, 23, 0.85);
    color: var(--unlock);
    font-size: 12px;
  }

  .have {
    position: absolute;
    top: 0;
    right: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 1px;
    height: 22px;
    min-width: 22px;
    padding: 0 3px;
    background: var(--picked);
    color: var(--picked-ink);
    font-size: var(--fs-caption);
    font-weight: 800;
    line-height: 1;
    box-shadow: 0 0 0 2px #0b1017;
  }

  .have svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  /* Two copies is the most a plan holds; a third would combine. */
  .tile.full {
    cursor: default;
  }
</style>
