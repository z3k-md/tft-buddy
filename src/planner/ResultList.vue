<script setup lang="ts">
  // What the search box finds. With a query: a list, the cursor row lit (↑/↓, Enter adds it),
  // then the comps that match (CompHits.vue).
  // Without one: the roster as a portrait grid: left-click adds, right-click takes one off,
  // grouped by cost, by origin or by class (a unit shows under each of its origins or classes;
  // by trait, every shared trait, when the catalog doesn't tell them apart) or A–Z. With "@":
  // the traits an emblem grants, with one point per copy. Rows keep a
  // fixed height, so nothing shifts while typing. Grouped by trait, the sections keep the order
  // they had when the roster appeared: counts change in place as units are added, and nothing
  // jumps under the pointer.
  import { computed, nextTick, ref, watch } from 'vue';
  import Art from './Art.vue';
  import CompHits from './CompHits.vue';
  import Lock from './Lock.vue';
  import type { TraitTally } from './tally';
  import TraitIcon from './TraitIcon.vue';
  import { byCostThenName, costVar, type CatalogIndex } from './catalog';
  import type { CatalogTrait, CatalogUnit, RosterGroup } from './types';
  import type { Hex } from './types';
  import { MAX_COPIES } from './types';
  import { useIcons } from '../art';
  import { rosterDrag } from './rosterDrag';
  import { tips, type TipTarget } from './tips';
  import { useMoreBelow } from './useMoreBelow';
  import type { FoundComps } from './useSearch';
  import { cssZoom } from './zoom';

  const props = defineProps<{
    index: CatalogIndex;
    mode: 'roster' | 'units' | 'bonus';
    units: CatalogUnit[];
    /** "@": the emblem traits found. */
    traits: CatalogTrait[];
    /** The comps found, listed after the units. */
    comps: FoundComps;
    /** The lit row, counted through the units (or traits), then the comps. */
    cursor: number;
    /** How many copies of each unit the plan has. */
    inPlan: Map<string, number>;
    /** Every unlockable champion's unit id: each wears a padlock. */
    unlockable: ReadonlySet<string>;
    /** The active plan: a new one re-sorts the trait groups. */
    planId: string;
    /** A one-line note over the results (the trait filter, a cost filter, Akali). */
    note: string | null;
    /** How the roster is grouped. */
    group: RosterGroup;
    byTrait: ReadonlyMap<string, TraitTally>;
  }>();
  const emit = defineEmits<{
    pick: [i: number];
    addUnit: [id: string];
    /** Dragged onto the board: add it at `hex`. */
    dropUnit: [id: string, hex: Hex];
    removeUnit: [id: string];
    removeEmblem: [traitId: string];
    hover: [i: number];
    group: [group: RosterGroup];
  }>();

  /** The groupings on offer: Origin and Class when the catalog tells them apart, else Trait. */
  const groups = computed<[RosterGroup, string][]>(() =>
    props.index.hasKinds
      ? [
          ['cost', 'Cost'],
          ['origin', 'Origin'],
          ['class', 'Class'],
          ['name', 'A–Z'],
        ]
      : [
          ['cost', 'Cost'],
          ['trait', 'Trait'],
          ['name', 'A–Z'],
        ]
  );

  interface Section {
    key: string;
    label: string;
    /** A cost section: its header is a coin and the cost, as the game's planner shows it. */
    cost?: number;
    trait?: CatalogTrait;
    have?: number;
    units: CatalogUnit[];
  }

  /** A trait's section: its units by cost, then name. */
  const traitSection = (t: CatalogTrait): Section => ({
    key: t.id,
    label: t.name,
    trait: t,
    have: props.byTrait.get(t.id)?.count ?? 0,
    units: props.units.filter((u) => u.traits.includes(t.id)).sort(byCostThenName),
  });

  /** The roster in its groups. */
  const sections = computed<Section[]>(() => {
    const all = props.units;
    if (props.group === 'name') {
      return [
        { key: 'all', label: '', units: [...all].sort((a, b) => a.name.localeCompare(b.name)) },
      ];
    }
    if (props.group !== 'cost') {
      // Traits in the frozen order (see traitOrder). Single-unit traits would be a section per
      // unit: they're left out.
      const rank = new Map(traitOrder.value.map((id, i) => [id, i]));
      const kind = props.group === 'origin' || props.group === 'class' ? props.group : null;
      const shared: Section[] = props.index
        .shared(kind)
        .map(traitSection)
        .filter((s) => s.units.length)
        .sort((a, b) => (rank.get(a.key) ?? 1e9) - (rank.get(b.key) ?? 1e9));
      // Units with only single-unit traits would otherwise be missing: they close the list.
      const grouped = new Set(shared.flatMap((s) => s.units.map((u) => u.id)));
      const rest = all.filter((u) => !grouped.has(u.id)).sort(byCostThenName);
      return rest.length ? [...shared, { key: 'other', label: 'Other', units: rest }] : shared;
    }
    return byCost.value.map(([cost, units]) => ({
      key: String(cost),
      label: `${cost} cost`,
      cost,
      units: [...units].sort((a, b) => a.name.localeCompare(b.name)),
    }));
  });

  /** Trait group order: the plan's traits first (most units first), then the rest by name. Worked
   * out when the roster appears, the grouping changes or another plan loads, not as units are
   * added, so the sections hold still while the player clicks champions in. */
  const traitOrder = ref<string[]>([]);
  function freezeOrder() {
    traitOrder.value = props.index.traits
      .map((t) => ({ id: t.id, name: t.name, have: props.byTrait.get(t.id)?.count ?? 0 }))
      .sort((a, b) => b.have - a.have || a.name.localeCompare(b.name))
      .map((t) => t.id);
  }
  watch(() => [props.group, props.planId, props.mode === 'roster'] as const, freezeOrder, {
    immediate: true,
  });

  /** The breakpoint the plan has reached in a trait (breakpoints ascend): its index, or -1. */
  function reached(t: CatalogTrait, have: number) {
    return t.breakpoints.filter((b) => have >= b).length - 1;
  }

  /** Base names two units share (the Akalis): their tiles show the full name. */
  const twins = computed(() => {
    const seen = new Set<string>();
    const twice = new Set<string>();
    for (const u of props.index.units) (seen.has(u.base_name) ? twice : seen).add(u.base_name);
    return twice;
  });

  const icons = useIcons();
  const list = ref<HTMLElement | null>(null);
  const byCost = computed(() => {
    const groups = new Map<number, CatalogUnit[]>();
    for (const u of props.units) groups.set(u.cost, [...(groups.get(u.cost) ?? []), u]);
    return [...groups].sort((a, b) => a[0] - b[0]);
  });

  /** A unit's trait icons for its tile's strip, in its trait order. */
  function traitIcons(u: CatalogUnit) {
    return u.traits.flatMap((id) => {
      const src = icons.trait(id, props.index.trait(id)?.icon ?? null);
      return src ? [{ id, src }] : [];
    });
  }

  function traitNames(u: CatalogUnit) {
    return u.traits.map((t) => props.index.trait(t)?.name ?? t).join(' · ');
  }

  /** A trait's tooltip on hover (tips.ts), none while a champion is dragged. */
  function tip(target: TipTarget, e: PointerEvent) {
    if (!rosterDrag.state.value) tips.enter(target, e.currentTarget as Element);
  }

  /** A champion's, as on the board. It opens beside the list, so it never covers the champions
   * next to the hovered one. */
  function unitTip(u: CatalogUnit, e: PointerEvent) {
    if (rosterDrag.state.value) return;
    const target: TipTarget = { kind: 'unit', id: u.id, build: true };
    tips.enter(target, e.currentTarget as Element, false, list.value);
  }

  // -------------------------------------------------------------------------------------------
  // Dragging a champion onto the board. A press that moves past the threshold is a drag, and
  // the click that follows its release is swallowed; one that doesn't stays a click (add).

  /** A drag just ended: swallow the click the release makes. */
  let justDragged = false;

  function onDragStart(e: PointerEvent, u: CatalogUnit) {
    if (e.button !== 0 || (props.inPlan.get(u.id) ?? 0) >= MAX_COPIES) return;
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    rosterDrag.begin(u.id, e, cssZoom(el));
  }

  function onDragMove(e: PointerEvent) {
    rosterDrag.move(e);
  }

  function onDragEnd(e: PointerEvent) {
    const { dragged, drop } = rosterDrag.finish(e);
    if (!dragged) return;
    justDragged = true;
    // The click comes right after pointerup, if at all: don't let a stale flag eat a later one.
    setTimeout(() => (justDragged = false), 0);
    if (drop) emit('dropUnit', drop.unitId, drop.hex);
  }

  function onDragCancel() {
    rosterDrag.cancel();
  }

  function swallowDragClick(e: MouseEvent) {
    if (!justDragged) return;
    justDragged = false;
    e.stopPropagation();
    e.preventDefault();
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

  const compCount = computed(() => props.comps.saved.length + props.comps.meta.length);

  const { more, measure } = useMoreBelow(list);
  watch(
    () => [props.units, props.traits, props.comps, props.mode, props.group],
    () => void nextTick(measure)
  );

  /** The cursor is following the pointer, whose row is in view: scrolling to it would slide the
   * list under the pointer. */
  let hovering = false;
  function onHover(i: number) {
    if (i === props.cursor) return;
    hovering = true;
    emit('hover', i);
  }

  // Keep the cursor row in view without a visible scrollbar.
  watch(
    () => [props.cursor, props.mode, props.units, props.traits],
    async () => {
      const hovered = hovering;
      hovering = false;
      await nextTick();
      if (hovered) return;
      const el = list.value?.querySelector<HTMLElement>('[aria-current="true"]');
      const box = list.value;
      if (!el || !box) return;
      // .list is positioned, so offsetTop counts from its top (and in its own, unzoomed pixels).
      const top = el.offsetTop;
      const bottom = top + el.offsetHeight;
      if (top < box.scrollTop) box.scrollTop = top - 4;
      // Clear of the fade over the list's bottom edge (.list.more).
      else if (bottom > box.scrollTop + box.clientHeight - 44)
        box.scrollTop = bottom - box.clientHeight + 44;
    }
  );
  watch(
    () => props.mode,
    () => list.value && (list.value.scrollTop = 0)
  );
</script>

<template>
  <div class="results">
    <div class="head">
      <template v-if="mode === 'bonus'">
        <span class="muted">Click or <kbd>↵</kbd> adds one · Right-click removes one</span>
      </template>
      <template v-else-if="note">
        <span class="note">{{ note }}</span>
      </template>
      <template v-else-if="mode === 'roster'">
        <span class="seg" role="tablist" aria-label="Group by">
          <button
            v-for="[g, label] in groups"
            :key="g"
            role="tab"
            :class="{ on: group === g }"
            :aria-selected="group === g"
            @click="emit('group', g)"
          >
            {{ label }}
          </button>
        </span>
      </template>
      <template v-else-if="!units.length && compCount">
        <span class="muted"
          >{{ compCount }} {{ compCount === 1 ? 'comp' : 'comps' }} · <kbd>↵</kbd> open</span
        >
      </template>
      <template v-else>
        <span class="muted"
          >{{ units.length }} {{ units.length === 1 ? 'unit' : 'units' }} · <kbd>↵</kbd> add ·
          <kbd>⇧↵</kbd> keep</span
        >
      </template>
    </div>

    <div
      ref="list"
      class="list"
      :class="{ more }"
      @scroll.passive="measure"
      @click.capture="swallowDragClick"
    >
      <!-- Roster: every unit, in its groups. -->
      <template v-if="mode === 'roster'">
        <section v-for="sec in sections" :key="sec.key" class="tier">
          <div
            v-if="sec.label"
            class="tier-head"
            :class="{ cost: sec.cost }"
            :aria-label="sec.label"
            @pointerenter="sec.trait && tip({ kind: 'trait', id: sec.trait.id }, $event)"
            @pointerleave="sec.trait && tips.leave()"
          >
            <TraitIcon
              v-if="sec.trait"
              :id="sec.trait.id"
              class="tier-icon"
              :icon="sec.trait.icon"
            />
            <template v-if="sec.cost">
              <svg class="coin" viewBox="0 0 20 16" width="20" height="16" aria-hidden="true">
                <g transform="rotate(-14 10 8)">
                  <path d="M2 6.5v3a8 5 0 0 0 16 0v-3z" fill="#8a7448" />
                  <ellipse cx="10" cy="6.5" rx="8" ry="5" fill="#cdb684" />
                  <ellipse cx="10" cy="6.5" rx="5" ry="3" fill="none" stroke="#a48c5a" />
                </g>
              </svg>
              <span class="tier-name">{{ sec.cost }}</span>
            </template>
            <span v-else class="tier-name">{{ sec.label }}</span>
            <span v-if="sec.trait" class="tier-bps">
              <template v-for="(b, i) in sec.trait.breakpoints" :key="b">
                <span v-if="i" class="sep">·</span>
                <span :class="{ hit: i === reached(sec.trait, sec.have ?? 0) }">{{ b }}</span>
              </template>
              <b class="tier-have" :class="{ empty: !sec.have }">{{ sec.have || '' }}</b>
            </span>
          </div>
          <div class="grid">
            <button
              v-for="u in sec.units"
              :key="u.id"
              class="tile"
              :class="{
                in: inPlan.get(u.id),
                full: (inPlan.get(u.id) ?? 0) >= MAX_COPIES,
                prismatic: u.cost === 7,
              }"
              :style="{ '--c': costVar(u.cost) }"
              :aria-label="u.name"
              :aria-pressed="!!inPlan.get(u.id)"
              @click="emit('addUnit', u.id)"
              @contextmenu.prevent="emit('removeUnit', u.id)"
              @pointerenter="unitTip(u, $event)"
              @pointerleave="tips.leave()"
              @pointerdown="onDragStart($event, u)"
              @pointermove="onDragMove"
              @pointerup="onDragEnd"
              @pointercancel="onDragCancel"
              @contentvisibilityautostatechange="u.cost === 7 && onDrawn($event)"
            >
              <span class="face">
                <span class="face-art"
                  ><Art :src="icons.unit(u.id, u.icon)" :label="u.name"
                /></span>
                <span class="face-traits" aria-hidden="true">
                  <img
                    v-for="t in traitIcons(u)"
                    :key="t.id"
                    :src="t.src"
                    alt=""
                    draggable="false"
                  />
                </span>
                <span v-if="unlockable.has(u.id)" class="locked"><Lock /></span>
                <span v-if="inPlan.get(u.id)" class="have">
                  <svg viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M3.5 8.5l3 3 6-7" />
                  </svg>
                  <b v-if="(inPlan.get(u.id) ?? 0) > 1">×{{ inPlan.get(u.id) }}</b>
                </span>
              </span>
              <span class="tile-name">{{ twins.has(u.base_name) ? u.name : u.base_name }}</span>
            </button>
          </div>
        </section>
      </template>

      <!-- Units found. -->
      <template v-else-if="mode === 'units'">
        <button
          v-for="(u, i) in units"
          :key="u.id"
          class="row"
          :class="{ on: i === cursor }"
          :aria-current="i === cursor"
          :style="{ '--c': costVar(u.cost) }"
          @click="emit('pick', i)"
          @contextmenu.prevent="emit('removeUnit', u.id)"
          @pointerenter="unitTip(u, $event)"
          @pointerleave="tips.leave()"
          @pointerdown="onDragStart($event, u)"
          @pointermove="(onHover(i), onDragMove($event))"
          @pointerup="onDragEnd"
          @pointercancel="onDragCancel"
        >
          <span class="portrait"><Art :src="icons.unit(u.id, u.icon)" :label="u.name" /></span>
          <span class="text">
            <span class="name"
              >{{ u.name }}<Lock v-if="unlockable.has(u.id)" class="name-lock"
            /></span>
            <span class="sub">{{ traitNames(u) }}</span>
          </span>
          <span v-if="inPlan.get(u.id)" class="have-pill"
            >✓ On team{{ (inPlan.get(u.id) ?? 0) > 1 ? ` ×${inPlan.get(u.id)}` : '' }}</span
          >
          <span class="cost">{{ u.cost }}</span>
        </button>
        <div v-if="!units.length && !compCount" class="none">Nothing matches</div>
        <CompHits
          v-if="compCount"
          :index="index"
          :comps="comps"
          :active-id="planId"
          :cursor="cursor - units.length"
          @hover="onHover(units.length + $event)"
          @open="emit('pick', units.length + $event)"
        />
      </template>

      <!-- +1 traits found. -->
      <template v-else>
        <button
          v-for="(t, i) in traits"
          :key="t.id"
          class="row trait"
          :class="{ on: i === cursor, plus: byTrait.get(t.id)?.bonus }"
          :aria-current="i === cursor"
          @contextmenu.prevent="emit('removeEmblem', t.id)"
          @pointerenter="(onHover(i), tip({ kind: 'trait', id: t.id }, $event))"
          @pointerleave="tips.leave()"
          @click="emit('pick', i)"
        >
          <span class="icon">
            <TraitIcon :id="t.id" :icon="t.icon" />
          </span>
          <span class="text">
            <span class="name">{{ t.name }}</span>
            <span class="sub">{{ t.breakpoints.join(' › ') }}</span>
          </span>
          <span v-if="byTrait.get(t.id)?.bonus" class="kind on"
            >×{{ byTrait.get(t.id)?.bonus }}</span
          >
          <span class="kind">+1</span>
        </button>
        <div v-if="!traits.length" class="none">No trait with an emblem matches</div>
      </template>
    </div>
  </div>
</template>

<style scoped>
  .results {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }

  .head {
    flex: none;
    display: flex;
    align-items: center;
    height: 40px;
    margin-bottom: 6px;
    padding: 0 4px;
    font-size: var(--fs-small);
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
  }

  .head b {
    color: var(--text);
  }

  .note {
    color: var(--accent);
    font-weight: 600;
  }

  kbd {
    font-family: inherit;
    font-size: var(--fs-caption);
    padding: 0 4px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.07);
    color: var(--text);
  }

  .list {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: none;
    padding: 2px;
  }

  .list::-webkit-scrollbar {
    display: none;
  }

  .list.more {
    mask-image: linear-gradient(180deg, #000 calc(100% - 44px), transparent);
  }

  .row {
    --c: var(--cost-1);
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 48px;
    padding: 0 10px 0 6px;
    border: 1px solid transparent;
    border-radius: 2px;
    background: transparent;
    text-align: left;
    cursor: pointer;
  }

  .row:hover:not(:disabled) {
    border-color: transparent;
    background: rgba(255, 255, 255, 0.035);
  }

  .row.on {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    border-color: color-mix(in srgb, var(--accent) 35%, transparent);
  }

  .portrait,
  .icon {
    position: relative;
    flex: none;
    width: 36px;
    height: 36px;
    border-radius: 2px;
    overflow: hidden;
  }

  .portrait::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 2px var(--c);
  }

  .icon {
    width: 32px;
    height: 32px;
    margin: 0 2px;
    border-radius: 2px;
    box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.6);
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    line-height: 1.2;
  }

  .name {
    font-size: var(--fs-body);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sub {
    font-size: var(--fs-caption);
    color: var(--faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .row.on .sub {
    color: var(--muted);
  }

  .cost {
    flex: none;
    width: 22px;
    height: 22px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 2px;
    background: color-mix(in srgb, var(--c) 22%, transparent);
    color: var(--c);
    font-size: var(--fs-caption);
    font-weight: 700;
  }

  .have-pill {
    flex: none;
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--picked);
    color: var(--picked-ink);
    font-size: var(--fs-caption);
    font-weight: 800;
  }

  .kind {
    flex: none;
    padding: 2px 7px;
    border: 1px dashed rgba(255, 255, 255, 0.18);
    border-radius: 2px;
    color: var(--faint);
    font-size: var(--fs-caption);
    font-weight: 700;
    letter-spacing: 0;
    text-transform: none;
  }

  .kind.on {
    border: 1px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 16%, transparent);
    color: var(--accent);
  }

  .row.trait .icon {
    display: grid;
    place-items: center;
    background: #1b222c;
  }

  .row.trait .icon img {
    width: 20px;
    height: 20px;
    object-fit: contain;
  }

  .none {
    padding: 14px 8px;
    font-size: var(--fs-caption);
    color: var(--faint);
  }

  /* Group toggle */
  .seg {
    display: flex;
    flex: 1;
    gap: 2px;
    padding: 3px;
    border-radius: 2px;
    background: rgba(0, 0, 0, 0.35);
  }

  .seg button {
    flex: 1;
    height: calc(var(--ctl) - 6px);
    border: 0;
    border-radius: 2px;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-small);
    font-weight: 600;
    cursor: pointer;
  }

  .seg button:hover {
    color: var(--text);
  }

  .seg button.on {
    background: rgba(255, 255, 255, 0.09);
    color: var(--text);
  }

  /* Roster grid */
  .tier {
    padding: 4px 2px 10px;
  }

  .tier-head {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 24px;
    margin-bottom: 6px;
    color: var(--muted);
    font-size: var(--fs-small);
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }

  /* A cost section's header: the gold coin and the cost, in plain cream as the game has it. */
  .tier-head.cost {
    gap: 6px;
    color: var(--text);
    font-size: var(--fs-body);
    letter-spacing: 0;
  }

  .coin {
    flex: none;
    width: 20px;
    height: 16px;
  }

  .tier-icon {
    width: 18px;
    height: 18px;
    opacity: 0.85;
  }

  .tier-bps {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 3px;
    font-size: var(--fs-caption);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0;
    color: var(--faint);
  }

  .tier-bps .hit {
    color: var(--accent);
  }

  .tier-bps .sep {
    opacity: 0.5;
  }

  /* Always in its slot, so the breakpoints line up down the list whether or not a section has
     units in the plan. Sized like the tab counts. */
  .tier-have {
    display: inline-grid;
    place-items: center;
    margin-left: 6px;
    width: 22px;
    height: 18px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 16%, transparent);
    color: var(--accent);
    font-size: var(--fs-caption);
    font-weight: 700;
  }

  .tier-have.empty {
    visibility: hidden;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px 8px;
  }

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
    contain-intrinsic-size: auto 84px auto 116px;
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
    height: 19%;
    padding: 0 4px 2px;
    background: #0d1216;
  }

  .face-traits img {
    width: 15px;
    height: 15px;
    object-fit: contain;
    filter: brightness(0) invert(0.92);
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

  /* A little into the gap beside it, so "Miss Fortune" fits. */
  .tile-name {
    margin-right: -4px;
    font-size: var(--fs-small);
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

  .name-lock {
    margin-left: 5px;
    color: var(--unlock);
    font-size: 0.85em;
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
    height: 26px;
    min-width: 26px;
    padding: 0 3px;
    background: var(--picked);
    color: var(--picked-ink);
    font-size: var(--fs-small);
    font-weight: 800;
    line-height: 1;
    box-shadow: 0 0 0 2px #0b1017;
  }

  .have svg {
    width: 20px;
    height: 20px;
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
