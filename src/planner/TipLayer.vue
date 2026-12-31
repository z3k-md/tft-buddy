<script setup lang="ts">
  // The open hover tooltip (tips.ts), drawn beside its anchor inside the planner.
  //
  // A trait's: the game's description and tiers, the reached ones lit, then every champion with
  // the trait, those in the plan in colour. Opened from an emblem, it starts with its recipe. Unlike
  // the game's, the champions are buttons: a click adds one to the plan, a right-click takes one
  // off, and hovering one shows a small card with its name and every trait it has. A champion's:
  // name, role, traits, for a champion the game unlocks the level and condition, and on the board
  // and in the roster the finished items it does best with (its first build in the stats pack).
  // Without the game text (none bundled for the set) both still show names, traits and tiers.
  // A control's is a line under it, saying what it does.
  import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
  import Art from './Art.vue';
  import type { PlannerBridge } from './bridge';
  import type { CatalogIndex } from './catalog';
  import { costVar } from './catalog';
  import type { GameText } from './gamedata';
  import { preferredBuild } from './stats';
  import type { TraitTally } from './tally';
  import TipText from './TipText.vue';
  import type { CatalogUnit } from './types';
  import { placeLabel, placeTip, tips } from './tips';
  import { useIcons } from '../art';
  import { clientRect, cssZoom } from './zoom';

  const props = defineProps<{
    index: CatalogIndex;
    text: GameText | null;
    tallies: readonly TraitTally[];
    /** Copies in the plan by unit id. */
    inPlan: ReadonlyMap<string, number>;
    bridge: PlannerBridge;
  }>();
  const emit = defineEmits<{
    add: [unitId: string];
    remove: [unitId: string];
  }>();
  const icons = useIcons();

  const open = tips.open;

  const traitTip = computed(() => {
    const o = open.value;
    if (o?.target.kind !== 'trait') return null;
    const trait = props.index.trait(o.target.id);
    if (!trait) return null;
    const count = props.tallies.find((t) => t.trait.id === trait.id)?.count ?? 0;
    const text = props.text?.trait(trait.id) ?? null;
    const emblem = o.target.emblem ? props.index.item(o.target.emblem) : undefined;
    return {
      trait,
      emblem,
      /** What the emblem is made of; empty for one that can't be crafted. */
      recipe: (emblem?.components ?? []).map(itemOf),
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

  function itemOf(id: string) {
    const item = props.index.item(id);
    return { name: item?.name ?? id, src: icons.item(id, item?.icon ?? null) };
  }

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

  const unitTip = computed(() => {
    const o = open.value;
    if (o?.target.kind !== 'unit') return null;
    const unit = props.index.unit(o.target.id);
    if (!unit) return null;
    const text = props.text?.unit(unit.id) ?? null;
    return {
      unit,
      role: text?.role ?? null,
      unlock: text?.unlock ?? null,
      traits: traitsOf(unit),
    };
  });

  const label = computed(() => {
    const target = open.value?.target;
    return target?.kind === 'label' ? target.text : null;
  });

  /** The preferred items of the champion whose tooltip is open; empty until Rust answers,
   * and without stats. */
  const preferred = shallowRef<{ name: string; src: string | null }[]>([]);
  async function loadPreferred() {
    preferred.value = [];
    const o = open.value;
    if (o?.target.kind !== 'unit' || !o.target.build) return;
    const builds = await props.bridge.statsBuilds(o.target.id, []).catch(() => null);
    const best = preferredBuild(builds);
    if (open.value !== o || !best) return;
    preferred.value = best.item_ids.map(itemOf);
    // Taller now, so it may no longer fit where it was.
    void place();
  }

  // Rects are client pixels; the planner may be zoomed (the panel zooms to the game's size).
  const box = ref<HTMLElement | null>(null);
  const pos = ref<{ left: number; top: number } | null>(null);
  async function place() {
    pos.value = null;
    await nextTick();
    const o = open.value;
    const el = box.value;
    const root = el?.offsetParent as HTMLElement | null;
    if (!o || !el || !root) return;
    const zoom = cssZoom(el);
    const r = clientRect(root);
    const anchor = {
      left: (o.rect.left - r.left) / zoom,
      right: (o.rect.right - r.left) / zoom,
      top: (o.rect.top - r.top) / zoom,
      bottom: (o.rect.bottom - r.top) / zoom,
    };
    const room = { w: root.clientWidth, h: root.clientHeight };
    pos.value =
      o.target.kind === 'label'
        ? placeLabel(anchor, el.offsetWidth, room)
        : placeTip(anchor, { w: el.offsetWidth, h: el.offsetHeight }, room);
  }
  watch(open, () => {
    void loadPreferred();
    void place();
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
    v-if="traitTip || unitTip || label"
    ref="box"
    class="tip"
    :class="{ wide: !!traitTip, says: !!label }"
    role="tooltip"
    :style="pos ? { left: `${pos.left}px`, top: `${pos.top}px` } : { visibility: 'hidden' }"
    @pointerenter="tips.hold()"
    @pointerleave="tips.leave()"
  >
    <template v-if="traitTip">
      <div class="head">
        <img v-if="traitTip.icon" class="ticon" :src="traitTip.icon" alt="" draggable="false" />
        <span class="name">{{ traitTip.emblem?.name ?? traitTip.trait.name }}</span>
      </div>
      <template v-if="traitTip.emblem">
        <div v-if="traitTip.recipe.length" class="recipe">
          <template v-for="(c, i) in traitTip.recipe" :key="i">
            <span v-if="i" class="label">+</span>
            <span class="item"><Art :src="c.src" :label="c.name" /></span>
            <span>{{ c.name }}</span>
          </template>
        </div>
        <div v-else class="label">Can’t be crafted</div>
        <div class="rule" />
      </template>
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

    <template v-else-if="unitTip">
      <div class="head between">
        <span class="name">
          {{ unitTip.unit.name }}
          <svg
            v-if="unitTip.unlock"
            class="ulock"
            viewBox="0 0 12 12"
            width="12"
            height="12"
            aria-label="unlockable"
          >
            <path
              d="M3.5 5V3.6a2.5 2.5 0 0 1 5 0V5M2.5 5h7v5.5h-7z"
              fill="none"
              stroke="currentColor"
              stroke-width="1.2"
            />
          </svg>
        </span>
        <span v-if="unitTip.role" class="role">{{ unitTip.role }}</span>
      </div>
      <div class="traits">
        <span v-for="t in unitTip.traits" :key="t.id" class="trait">
          <img v-if="t.icon" :src="t.icon" alt="" draggable="false" />{{ t.name }}
        </span>
      </div>
      <template v-if="unitTip.unlock">
        <div class="rule" />
        <div class="between">
          <span class="label">Unlock</span>
          <span v-if="unitTip.unlock.level" class="level">Req. Lv {{ unitTip.unlock.level }}</span>
        </div>
        <p v-if="unitTip.unlock.text" class="desc">{{ unitTip.unlock.text }}</p>
      </template>
      <template v-if="preferred.length">
        <div class="rule" />
        <span class="label">Preferred items</span>
        <div class="items">
          <span v-for="(i, k) in preferred" :key="k" class="item" :title="i.name">
            <Art :src="i.src" :label="i.name" />
          </span>
        </div>
      </template>
    </template>

    <template v-else>{{ label }}</template>
  </div>
</template>

<style scoped>
  .tip {
    position: absolute;
    z-index: 60;
    width: 236px;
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

  .tip.wide {
    width: 310px;
  }

  /* The pointer goes through it to what it covers. */
  .tip.says {
    width: max-content;
    padding: 5px 10px 6px;
    font-weight: 600;
    white-space: nowrap;
    pointer-events: none;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 7px;
    margin-bottom: 6px;
  }

  .between {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
  }

  .name {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--fs-body);
    font-weight: 700;
  }

  .ticon {
    width: 18px;
    height: 18px;
  }

  .ulock {
    color: var(--muted);
  }

  .role {
    color: #c9b37a;
    font-size: var(--fs-caption);
    white-space: nowrap;
  }

  p {
    margin: 0 0 5px;
  }

  .desc {
    color: #cfd6de;
  }

  .tier {
    color: var(--faint);
  }

  .tier.on {
    color: var(--text);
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

  .traits {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .trait {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: #cfd6de;
  }

  .trait img {
    width: 14px;
    height: 14px;
  }

  .rule {
    margin: 8px 0 6px;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
  }

  .label {
    color: var(--muted);
  }

  .recipe {
    display: flex;
    align-items: center;
    gap: 7px;
    font-weight: 600;
    line-height: 1.2;
  }

  .items {
    display: flex;
    gap: 5px;
    margin-top: 5px;
  }

  .item {
    flex: none;
    width: 32px;
    height: 32px;
    border: 1px solid var(--outline);
    border-radius: 2px;
    overflow: hidden;
  }

  .level {
    color: #f07171;
    font-size: var(--fs-caption);
  }

  .tip .desc:last-child {
    margin-bottom: 0;
  }
</style>
