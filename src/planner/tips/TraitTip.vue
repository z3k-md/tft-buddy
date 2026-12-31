<script setup lang="ts">
  // A trait's tooltip: the game's description and tiers, the reached ones lit, then every champion
  // with the trait, those in the plan in colour. Unlike the game's, the champions are buttons: a
  // click adds one to the plan, a right-click takes one off, and hovering one shows a small card
  // with its name and every trait it has.
  import { computed, nextTick, ref, shallowRef } from 'vue';
  import Art from '../../ui/Art.vue';
  import type { CatalogIndex } from '../catalog';
  import { costVar } from '../../ui/colours';
  import type { GameText } from './gamedata';
  import TipText from './TipText.vue';
  import TraitIcon from '../../ui/TraitIcon.vue';
  import TraitLines from './TraitLines.vue';
  import type { CatalogTrait, CatalogUnit } from '../../contract';
  import { useIcons } from '../../art';

  const props = defineProps<{
    index: CatalogIndex;
    text: GameText | null;
    trait: CatalogTrait;
    /** How many the plan counts toward it. */
    count: number;
    /** Copies in the plan by unit id. */
    inPlan: ReadonlyMap<string, number>;
  }>();
  const emit = defineEmits<{
    add: [unitId: string];
    remove: [unitId: string];
  }>();
  const icons = useIcons();

  const tip = computed(() => props.text?.trait(props.trait.id) ?? null);
  /** The tiers with text; without any (no game text, or only a placeholder), the catalog's
   * breakpoints show instead. */
  const tiers = computed(() => (tip.value?.effects ?? []).filter((e) => e.text.length));
  const members = computed(() => props.index.membersOf(props.trait.id));

  // The card: centred over its champion's face, kept inside the tooltip's edge, hidden until it's
  // measured. In layout pixels inside `.faces`.
  const faces = ref<HTMLElement | null>(null);
  const card = ref<HTMLElement | null>(null);
  const hovered = shallowRef<CatalogUnit | null>(null);
  const cardPos = ref<{ left: number; top: number } | null>(null);
  async function hover(unit: CatalogUnit, e: PointerEvent) {
    const face = e.currentTarget as HTMLElement;
    hovered.value = unit;
    cardPos.value = null;
    await nextTick();
    if (hovered.value !== unit || !card.value || !faces.value) return;
    const w = card.value.offsetWidth;
    const centred = face.offsetLeft + (face.offsetWidth - w) / 2;
    cardPos.value = {
      // The tooltip's padding is room too: the card may reach its border.
      left: Math.max(-8, Math.min(centred, faces.value.clientWidth - w + 8)),
      top: face.offsetTop - card.value.offsetHeight - 6,
    };
  }
</script>

<template>
  <div class="head">
    <TraitIcon :id="trait.id" class="ticon" :icon="trait.icon" />
    <span class="name">{{ trait.name }}</span>
  </div>
  <p v-if="tip?.desc.length" class="desc"><TipText :spans="tip.desc" /></p>
  <p
    v-for="(e, i) in tiers"
    :key="i"
    class="tier"
    :class="{ on: !e.conditional && count >= e.min }"
  >
    <TipText :spans="e.text" />
  </p>
  <p v-if="tip?.post.length" class="desc post"><TipText :spans="tip.post" /></p>
  <p v-if="!tiers.length && trait.breakpoints.length > 1" class="tier on">
    <template v-for="(b, i) in trait.breakpoints" :key="b">
      <span v-if="i"> › </span>
      <b v-if="count >= b">{{ b }}</b>
      <span v-else class="off">{{ b }}</span>
    </template>
  </p>
  <div ref="faces" class="faces">
    <button
      v-for="u in members"
      :key="u.id"
      class="face"
      :class="{ held: inPlan.has(u.id) }"
      :style="{ '--c': costVar(u.cost) }"
      :aria-label="u.name"
      @click="emit('add', u.id)"
      @contextmenu.prevent="inPlan.has(u.id) && emit('remove', u.id)"
      @pointerenter="hover(u, $event)"
      @pointerleave="hovered = null"
    >
      <Art :src="icons.unit(u.id, u.icon)" :label="u.name" />
      <span v-if="index.unlockable.has(u.id)" class="lock" aria-label="unlockable">
        <svg viewBox="0 0 12 12" width="9" height="9" aria-hidden="true">
          <path
            d="M3.5 5V3.6a2.5 2.5 0 0 1 5 0V5M2.5 5h7v5.5h-7z"
            fill="none"
            stroke="currentColor"
            stroke-width="1.3"
          />
        </svg>
      </span>
    </button>
    <div
      v-if="hovered"
      ref="card"
      class="card"
      :style="[
        { '--c': costVar(hovered.cost) },
        cardPos ? { left: `${cardPos.left}px`, top: `${cardPos.top}px` } : { visibility: 'hidden' },
      ]"
    >
      <span class="card-name">{{ hovered.name }}</span>
      <TraitLines :index="index" :unit="hovered" />
    </div>
  </div>
  <div class="hint">Click to add · right-click to remove</div>
</template>

<style scoped>
  .ticon {
    width: 18px;
    height: 18px;
  }

  .tier {
    color: var(--faint);
  }

  .tier.on {
    color: var(--text);
  }

  .tier:not(.on) :deep(.stat-icon) {
    opacity: 0.5;
  }

  .post {
    margin-top: 7px;
  }

  .tier .off {
    color: var(--faint);
  }

  .faces {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-top: 9px;
  }

  .face {
    position: relative;
    width: 38px;
    height: 38px;
    padding: 0;
    border: 2px solid var(--c);
    border-radius: 2px;
    background: #000;
    cursor: pointer;
    filter: grayscale(1) brightness(0.55);
    transition:
      filter 80ms,
      transform 80ms;
  }

  .face.held {
    filter: none;
  }

  .face:hover {
    filter: none;
    transform: translateY(-1px);
    box-shadow: 0 0 0 2px var(--accent);
  }

  .lock {
    position: absolute;
    top: -5px;
    right: -5px;
    display: grid;
    place-items: center;
    width: 14px;
    height: 14px;
    border: 1px solid rgba(255, 255, 255, 0.35);
    border-radius: 50%;
    background: #10151c;
    color: #dfe5ec;
  }

  /* A hovered champion's card: its name in its cost colour over its traits, the tooltip's own
     look one size down. It never takes the pointer, so the face under it stays hovered. */
  .card {
    position: absolute;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 120px;
    padding: 6px 9px 7px;
    border: 1px solid rgba(201, 170, 113, 0.5);
    border-top: 2px solid var(--c);
    border-radius: 2px;
    background: #0a0e13;
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.6);
    font-size: var(--fs-caption);
    white-space: nowrap;
    pointer-events: none;
  }

  .card-name {
    margin-bottom: 1px;
    color: var(--text);
    font-size: var(--fs-small);
    font-weight: 700;
  }

  .hint {
    margin-top: 7px;
    color: var(--faint);
    font-size: var(--fs-caption);
  }
</style>
