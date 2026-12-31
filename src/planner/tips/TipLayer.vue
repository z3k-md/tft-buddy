<script setup lang="ts">
  // The open hover tooltip (tips.ts), drawn beside its anchor inside the planner.
  //
  // A trait's: the game's description and tiers, the reached ones lit, then every champion with
  // the trait, those in the plan in colour. Unlike the game's, the champions are buttons: a click
  // adds one to the plan, a right-click takes one off, and hovering one shows a small card with its
  // name and every trait it has. A champion's is UnitTip.vue, on the board and in the roster with
  // the three finished items it does best with; an item's ItemTip.vue, an emblem's with its trait's
  // under it. Pointing at a champion or an item in one of those opens its own beside it.
  // Without the game text (none bundled for the set) they still show names, traits and tiers.
  // A control's is a line under it, saying what it does.
  import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
  import Art from '../../ui/Art.vue';
  import type { CatalogIndex } from '../catalog';
  import { costVar } from '../catalog';
  import type { GameText } from './gamedata';
  import ItemTip from './ItemTip.vue';
  import type { HeldBy } from '../contract/statsTypes';
  import type { TraitTally } from '../tally';
  import TipText from './TipText.vue';
  import type { CatalogUnit } from '../contract/types';
  import { placeLabel, placeTip, tips, type TipTarget } from '../../ui/tips';
  import UnitTip from './UnitTip.vue';
  import { useIcons } from '../../art';
  import { clientRect, cssZoom } from '../../ui/zoom';

  const props = defineProps<{
    index: CatalogIndex;
    text: GameText | null;
    tallies: readonly TraitTally[];
    /** Copies in the plan by unit id. */
    inPlan: ReadonlyMap<string, number>;
    /** The items each champion does best with, by unit id. */
    preferred: Readonly<Record<string, readonly string[]>>;
    /** Who holds each item most, by item id. */
    heldBy: Readonly<Record<string, readonly HeldBy[]>>;
  }>();
  const emit = defineEmits<{
    add: [unitId: string];
    remove: [unitId: string];
  }>();
  const icons = useIcons();

  const open = tips.open;

  const traitTip = computed(() => {
    const target = open.value?.target;
    const id = target?.kind === 'trait' ? target.id : itemTip.value?.item.grants_trait;
    const trait = id && props.index.trait(id);
    if (!trait) return null;
    const count = props.tallies.find((t) => t.trait.id === trait.id)?.count ?? 0;
    const text = props.text?.trait(trait.id) ?? null;
    return {
      trait,
      icon: icons.trait(trait.id, trait.icon),
      count,
      text,
      /** The tiers with text; without any (no game text, or only a placeholder), the
       * catalog's breakpoints show instead. */
      tiers: (text?.effects ?? []).filter((e) => e.text.length),
      members: props.index.membersOf(trait.id).map((u) => ({
        unit: u,
        src: icons.unit(u.id, u.icon),
        held: (props.inPlan.get(u.id) ?? 0) > 0,
        locked: props.index.unlockable.has(u.id),
      })),
    };
  });

  /** A champion's traits, each with its icon. */
  function traitsOf(unit: CatalogUnit) {
    return unit.traits.flatMap((id) => {
      const t = props.index.trait(id);
      return t ? [{ id, name: t.name, icon: icons.trait(id, t.icon) }] : [];
    });
  }

  // The card over a hovered champion in a trait's tooltip: centred over its face, kept inside
  // the tooltip's edge, hidden until it's measured. Rects are layout pixels inside `.faces`.
  const faces = ref<HTMLElement | null>(null);
  const card = ref<HTMLElement | null>(null);
  const hovered = shallowRef<{ unit: CatalogUnit; center: number; top: number } | null>(null);
  const cardPos = ref<{ left: number; top: number } | null>(null);
  async function hoverFace(unit: CatalogUnit, e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    hovered.value = { unit, center: el.offsetLeft + el.offsetWidth / 2, top: el.offsetTop };
    cardPos.value = null;
    await nextTick();
    const h = hovered.value;
    if (!h || h.unit.id !== unit.id || !card.value || !faces.value) return;
    const w = card.value.offsetWidth;
    // The tooltip's padding is room too: the card may reach its border.
    const left = Math.max(-8, Math.min(h.center - w / 2, faces.value.clientWidth - w + 8));
    cardPos.value = { left, top: h.top - card.value.offsetHeight - 6 };
  }
  function leaveFace() {
    hovered.value = null;
  }
  watch(open, leaveFace);

  /** What a champion's or an item's tooltip shows. */
  function unitOf(target: TipTarget | undefined) {
    const unit = target?.kind === 'unit' && props.index.unit(target.id);
    if (!unit) return null;
    return { unit, items: target.build ? (props.preferred[unit.id] ?? []) : [] };
  }
  function itemOf(target: TipTarget | undefined) {
    const item = target?.kind === 'item' && props.index.item(target.id);
    if (!item) return null;
    return { item, games: target.games, heldBy: props.heldBy[item.id] ?? [] };
  }
  const unitTip = computed(() => unitOf(open.value?.target));
  const itemTip = computed(() => itemOf(open.value?.target));

  // The one beside it, of what's pointed at in it.
  const peeked = shallowRef<{ target: TipTarget; on: Element } | null>(null);
  const peekUnit = computed(() => unitOf(peeked.value?.target));
  const peekItem = computed(() => itemOf(peeked.value?.target));
  function peek(target: TipTarget | null, on: Element) {
    peeked.value = target && { target, on };
  }
  watch(open, () => (peeked.value = null));

  const label = computed(() => {
    const target = open.value?.target;
    return target?.kind === 'label' ? target.text : null;
  });

  // Rects are client pixels; the planner may be zoomed (the panel zooms to the game's size).
  const box = ref<HTMLElement | null>(null);
  const pos = ref<{ left: number; top: number } | null>(null);
  const peekBox = ref<HTMLElement | null>(null);
  const peekPos = ref<{ left: number; top: number } | null>(null);
  /** A client rect in the planner's own pixels, for a tooltip in it. */
  function within(root: HTMLElement, rect: DOMRect) {
    const zoom = cssZoom(root);
    const r = clientRect(root);
    return {
      left: (rect.left - r.left) / zoom,
      right: (rect.right - r.left) / zoom,
      top: (rect.top - r.top) / zoom,
      bottom: (rect.bottom - r.top) / zoom,
    };
  }
  async function place() {
    pos.value = null;
    await nextTick();
    const o = open.value;
    const el = box.value;
    const root = el?.offsetParent as HTMLElement | null;
    if (!o || !el || !root) return;
    const anchor = within(root, o.rect);
    const room = { w: root.clientWidth, h: root.clientHeight };
    pos.value =
      o.target.kind === 'label'
        ? placeLabel(anchor, el.offsetWidth, room)
        : placeTip(anchor, { w: el.offsetWidth, h: el.offsetHeight }, room);
  }
  watch(open, place);
  watch(peeked, async (p) => {
    peekPos.value = null;
    await nextTick();
    const el = peekBox.value;
    const root = el?.offsetParent as HTMLElement | null;
    if (!p || peeked.value !== p || !el || !root || !box.value) return;
    const { left, right } = within(root, clientRect(box.value));
    const { top } = within(root, clientRect(p.on));
    peekPos.value = placeTip(
      { left, right, top },
      { w: el.offsetWidth, h: el.offsetHeight },
      { w: root.clientWidth, h: root.clientHeight }
    );
  });
  // The plan changing under an open trait tooltip (a champion added) can change its height.
  watch(
    () => props.inPlan,
    () => {
      if (open.value) void place();
    }
  );

  /** A press anywhere else (a drag, a click on the board) closes it. */
  function onPointerDown(e: PointerEvent) {
    // Also when nothing is open yet: a press (a drag starting) cancels a tooltip about to open.
    if (!box.value?.contains(e.target as Node)) tips.close();
  }
  onMounted(() => {
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('wheel', tips.close, { passive: true });
    window.addEventListener('blur', tips.close);
  });
  onBeforeUnmount(() => {
    window.removeEventListener('pointerdown', onPointerDown, true);
    window.removeEventListener('wheel', tips.close);
    window.removeEventListener('blur', tips.close);
    tips.close();
  });
</script>

<template>
  <div
    v-if="traitTip || unitTip || itemTip || label"
    ref="box"
    class="tip"
    :class="{ wide: !!traitTip, item: !!itemTip, says: !!label }"
    role="tooltip"
    :style="pos ? { left: `${pos.left}px`, top: `${pos.top}px` } : { visibility: 'hidden' }"
    @pointerenter="tips.hold()"
    @pointerleave="tips.leave()"
  >
    <ItemTip v-if="itemTip" v-bind="itemTip" :index="index" :text="text" @peek="peek" />
    <div v-if="itemTip && traitTip" class="rule" />
    <UnitTip v-if="unitTip" v-bind="unitTip" :index="index" :text="text" @peek="peek" />
    <template v-if="traitTip">
      <div class="head">
        <img v-if="traitTip.icon" class="ticon" :src="traitTip.icon" alt="" draggable="false" />
        <span class="name">{{ traitTip.trait.name }}</span>
      </div>
      <p v-if="traitTip.text?.desc.length" class="desc"><TipText :spans="traitTip.text.desc" /></p>
      <p
        v-for="(e, i) in traitTip.tiers"
        :key="i"
        class="tier"
        :class="{ on: !e.conditional && traitTip.count >= e.min }"
      >
        <TipText :spans="e.text" />
      </p>
      <p v-if="traitTip.text?.post.length" class="desc post">
        <TipText :spans="traitTip.text.post" />
      </p>
      <p v-if="!traitTip.tiers.length && traitTip.trait.breakpoints.length > 1" class="tier on">
        <template v-for="(b, i) in traitTip.trait.breakpoints" :key="b">
          <span v-if="i"> › </span>
          <b v-if="traitTip.count >= b">{{ b }}</b>
          <span v-else class="off">{{ b }}</span>
        </template>
      </p>
      <div ref="faces" class="faces">
        <button
          v-for="m in traitTip.members"
          :key="m.unit.id"
          class="face"
          :class="{ held: m.held }"
          :style="{ '--c': costVar(m.unit.cost) }"
          :aria-label="m.unit.name"
          @click="emit('add', m.unit.id)"
          @contextmenu.prevent="m.held && emit('remove', m.unit.id)"
          @pointerenter="hoverFace(m.unit, $event)"
          @pointerleave="leaveFace"
        >
          <Art :src="m.src" :label="m.unit.name" />
          <span v-if="m.locked" class="lock" aria-label="unlockable">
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
            { '--c': costVar(hovered.unit.cost) },
            cardPos
              ? { left: `${cardPos.left}px`, top: `${cardPos.top}px` }
              : { visibility: 'hidden' },
          ]"
        >
          <span class="card-name">{{ hovered.unit.name }}</span>
          <span v-for="t in traitsOf(hovered.unit)" :key="t.id" class="trait">
            <img v-if="t.icon" :src="t.icon" alt="" draggable="false" />{{ t.name }}
          </span>
        </div>
      </div>
      <div class="hint">Click to add · right-click to remove</div>
    </template>
    <template v-if="label">{{ label }}</template>
  </div>
  <div
    v-if="peekUnit || peekItem"
    ref="peekBox"
    class="tip peek"
    :class="{ item: !!peekItem }"
    :style="
      peekPos ? { left: `${peekPos.left}px`, top: `${peekPos.top}px` } : { visibility: 'hidden' }
    "
  >
    <UnitTip v-if="peekUnit" v-bind="peekUnit" :index="index" :text="text" />
    <ItemTip v-if="peekItem" v-bind="peekItem" :index="index" :text="text" />
  </div>
</template>

<style scoped>
  .tip {
    position: absolute;
    z-index: 60;
    /* As wide as this, or as its longest line that can't wrap. */
    width: min-content;
    min-width: 236px;
    padding: 10px 12px 11px;
    border: 1px solid rgba(201, 170, 113, 0.5);
    border-radius: 2px;
    background: rgba(10, 14, 19, 0.97);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.6);
    color: var(--text);
    font-size: var(--fs-small);
    line-height: 1.45;
    pointer-events: auto;
  }

  .tip.item {
    min-width: 270px;
  }

  .tip.wide {
    min-width: 310px;
  }

  .tip.peek {
    pointer-events: none;
  }

  /* The pointer goes through it to what it covers. */
  .tip.says {
    width: max-content;
    min-width: 0;
    padding: 5px 10px 6px;
    font-weight: 600;
    white-space: nowrap;
    pointer-events: none;
  }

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

<!-- What the tooltips share. -->
<style>
  .tip .head {
    display: flex;
    align-items: center;
    gap: 7px;
    margin-bottom: 6px;
  }

  .tip .between {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
  }

  .tip .name {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--fs-body);
    font-weight: 700;
    white-space: nowrap;
  }

  .tip .aside {
    color: #c9b37a;
    font-size: var(--fs-caption);
    white-space: nowrap;
  }

  .tip p {
    margin: 0 0 5px;
  }

  .tip p:last-child {
    margin-bottom: 0;
  }

  .tip .desc {
    color: #cfd6de;
  }

  .tip .trait {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: #cfd6de;
  }

  .tip .trait img {
    width: 14px;
    height: 14px;
  }

  .tip .rule {
    margin: 8px 0 6px;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
  }

  .tip .label {
    color: var(--muted);
  }
</style>
