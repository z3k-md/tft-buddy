<script setup lang="ts">
  // A champion on the board: the portrait framed in its cost's colour, its traits and its name, and
  // round the rim what else there is to say of it. No star level: a plan picks champions.
  import { computed } from 'vue';
  import Art from '../../ui/Art.vue';
  import { costVar, type CatalogIndex } from '../catalog';
  import Face from '../parts/Face.vue';
  import Lock from '../../ui/Lock.vue';
  import { tips } from '../../ui/tips';
  import { useIcons } from '../../art';

  const props = defineProps<{
    index: CatalogIndex;
    id: string;
    /** What it holds. */
    items: readonly string[];
    /** Where it comes from, when it isn't on the plan's board yet. */
    joins?: 'buy' | 'bench';
    /** The player has it, on a board that isn't the plan's. */
    owned: boolean;
    /** Ticked off this match: the shop has stopped marking it. */
    done: boolean;
    /** Something is dragged: no tooltips. */
    dragging: boolean;
  }>();
  const emit = defineEmits<{
    /** Its tick clicked: mark it in the shop again. */
    resume: [];
  }>();

  const icons = useIcons();
  const unit = computed(() => props.index.unit(props.id));
  const name = computed(() => props.index.nameOf(props.id));
  const cost = computed(() => unit.value?.cost ?? 1);
  const traits = computed(() =>
    (unit.value?.traits ?? []).map((id) => ({
      id,
      src: icons.trait(id, props.index.trait(id)?.icon ?? null),
    }))
  );
  /** Its items have the foot, where its tick would be. */
  const ticksAbove = computed(() => props.done && props.items.length > 0);

  // A champion's tooltip over its hex, a trait's over one of its badges.
  const target = computed(() => ({ kind: 'unit', id: props.id, build: true }) as const);
  function enter(e: PointerEvent) {
    if (!props.dragging) tips.enter(target.value, e.currentTarget as Element);
  }
  function badgeEnter(id: string, e: PointerEvent) {
    if (!props.dragging) tips.enter({ kind: 'trait', id }, e.currentTarget as Element);
  }
  /** Off a badge, still on its champion: back to the champion's tooltip. */
  function badgeLeave(e: PointerEvent) {
    const hex = (e.currentTarget as Element).closest('.unit');
    const back = e.relatedTarget instanceof Node && hex?.contains(e.relatedTarget);
    if (back && !props.dragging) tips.enter(target.value, hex, true);
    else tips.leave();
  }
</script>

<template>
  <div
    class="unit"
    :class="{ prismatic: cost === 7 }"
    :style="{ '--c': costVar(cost) }"
    @pointerenter="enter"
    @pointerleave="tips.leave()"
  >
    <div class="ring" />
    <div class="frame hex-frame">
      <div class="portrait hex-face">
        <Art :src="icons.unit(id, unit?.icon ?? null)" :label="name" />
        <span v-if="traits.length" class="badges">
          <span
            v-for="t in traits"
            :key="t.id"
            class="glyph"
            @pointerenter="badgeEnter(t.id, $event)"
            @pointerleave="badgeLeave"
            ><img v-if="t.src" :src="t.src" alt="" draggable="false"
          /></span>
        </span>
        <span class="nameplate" :class="{ long: name.length > 10 }">{{ name }}</span>
      </div>
    </div>
    <span v-if="index.unlockable.has(id) && !ticksAbove" class="lock-badge"><Lock /></span>
    <span v-if="joins" class="join-badge" :class="joins">{{ joins }}</span>
    <span v-if="owned" class="owned-badge" title="On your board"
      ><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8.5l3 3 6-7" /></svg
    ></span>
    <span v-if="items.length" class="holds">
      <Face v-for="(item, n) in items" :id="item" :key="n" :index="index" @pointerdown.stop />
    </span>
    <button
      v-if="done"
      class="done-badge"
      :class="{ above: ticksAbove }"
      title="Not highlighted this match. Click to highlight it again."
      :aria-label="`Highlight ${name} in the shop again`"
      @pointerdown.stop
      @click="emit('resume')"
    >
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8.5l3 3 6-7" /></svg>2★
    </button>
  </div>
</template>

<style scoped src="./token.css"></style>
<style scoped>
  /* About to step aside for a champion dropped from the roster. */
  .unit.bumped {
    opacity: 0.35;
    scale: 0.9;
  }

  .fixed .unit {
    cursor: pointer;
  }

  .ring {
    position: absolute;
    inset: -3px;
    clip-path: var(--hex-clip);
    background: var(--accent);
    opacity: 0;
    transition: opacity 90ms;
  }

  .unit.empowered .ring {
    opacity: 0.85;
    background: #38bdf8;
  }

  .unit.lit .ring {
    opacity: 0.55;
    background: #f5e7b8;
  }

  .unit.selected .ring {
    opacity: 1;
    background: var(--gold-bright);
  }

  .nameplate.long {
    font-size: 9.5px;
  }

  /* Its traits' badges in a row across the top, clear of the nameplate however many it has; each
     opens the trait's tooltip. Each badge is a `.glyph`. */
  .badges {
    position: absolute;
    left: 50%;
    top: 12%;
    transform: translateX(-50%);
    display: flex;
    gap: 1px;
  }

  /* A light rim, a dark hex inside it, and the icon small enough that the hex never clips it:
     Data Dragon's trait icons run to the edge of their square. */
  .glyph {
    position: relative;
    display: grid;
    place-items: center;
    width: 15px;
    height: 17px;
    clip-path: var(--hex-clip);
    background: rgba(220, 205, 160, 0.85);
    cursor: help;
  }

  .glyph::before {
    content: '';
    position: absolute;
    inset: 1px;
    clip-path: inherit;
    background: #0b0e13;
  }

  .glyph img {
    position: relative;
    width: 9px;
    height: 9px;
    object-fit: contain;
  }

  .small .badges {
    display: none;
  }

  .dragging .glyph {
    cursor: inherit;
  }

  /* The marks round its rim, each centred on a tip of the hex. */
  .lock-badge,
  .done-badge,
  .owned-badge,
  .join-badge,
  .holds {
    position: absolute;
    left: 50%;
    z-index: 2;
    transform: translateX(-50%);
  }

  /* An unlockable champion: a padlock on the hex's top tip. */
  .lock-badge {
    top: -5px;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border: 1px solid color-mix(in srgb, var(--unlock) 55%, transparent);
    border-radius: 50%;
    background: var(--bg);
    color: var(--unlock);
    font-size: 11px;
    pointer-events: none;
  }

  /* Ticked off: done with in the shop, so its tick hangs on the hex's bottom tip. */
  .done-badge {
    bottom: -4px;
    display: flex;
    align-items: center;
    gap: 2px;
    height: 17px;
    padding: 0 6px 0 4px;
    border: 1px solid var(--accent);
    border-radius: 9px;
    background: var(--bg);
    color: var(--gold-bright);
    font-size: 10px;
    font-weight: 700;
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
    pointer-events: auto;
  }

  .done-badge.above {
    top: -5px;
    bottom: auto;
  }

  .done-badge:hover {
    background: var(--accent);
    color: var(--accent-ink);
  }

  .done-badge svg,
  .owned-badge svg {
    width: 13px;
    height: 13px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .done-badge svg {
    width: 10px;
    height: 10px;
  }

  /* What it holds, over the hex's bottom tip. */
  .holds {
    bottom: -7px;
    display: flex;
    pointer-events: auto;
  }

  .holds .face {
    width: 21px;
    height: 21px;
    border: 1px solid #050a10;
  }

  .owned-badge {
    top: -6px;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--picked);
    color: var(--picked-ink);
  }

  .join-badge {
    bottom: -5px;
    padding: 0 6px;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 10px;
    font-weight: 800;
    line-height: 15px;
    text-transform: uppercase;
  }

  .join-badge.buy {
    background: var(--picked);
    color: var(--picked-ink);
  }
</style>
