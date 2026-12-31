<script setup lang="ts">
  // The 4×7 board. Units sit on pointy-top hexes (row 0, the front, at the top; rows 1 and 3 half
  // a hex right), framed in their cost colour. Pointer drags move a unit or drop it on another to
  // swap (a drop off the hexes puts it back); a right-click removes it. A champion dragged in from
  // the roster is aimed here (rosterDrag.ts). Every unit stands on one hex, Baron Nashor too. A
  // summon (Rock's Infernal Idol) stands in a unit frame in its trait's tier colour, so it grows
  // as Rock does: it can be dragged to a free hex, nothing more. An instrument (Beach Pop's
  // Maracas and Pan Flute) stands in a sea-blue frame and tints the hexes it empowers, and the
  // allies standing there get a sea-blue ring. Every change goes out as an event: the plan only
  // changes when Rust's new state comes back. A click (a press that doesn't drag) selects a unit.
  // Each champion can wear the items it does best with, over the hex's bottom tip.
  // Units carry no star level: a plan picks champions. One the player ticked off in the shop wears
  // a tick at its foot, or its top when items are there, until the match ends; a click on it has the shop mark the champion again.
  import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
  import Art from './Art.vue';
  import {
    aimRosterDrop,
    followDrag,
    geometry,
    hexKey,
    hexOrigin,
    judgeMove,
    sameHex,
    neighbours,
    unitKeys,
    type Geometry,
  } from './board';
  import { costVar, type CatalogIndex } from './catalog';
  import Face from './Face.vue';
  import type { Hex, PlanSummon, PlanUnit } from './types';
  import Lock from './Lock.vue';
  import { BOARD_COLS, BOARD_ROWS } from './types';
  import { bundledArt, useIcons } from '../art';
  import { DRAG_THRESHOLD, rosterDrag } from './rosterDrag';
  import { tips } from './tips';
  import { styleVar, type TraitTally } from './tally';
  import { clientRect, cssZoom } from './zoom';

  const props = defineProps<{
    index: CatalogIndex;
    units: PlanUnit[];
    summons: PlanSummon[];
    /** Plan indices to light up (a trait's contributors); null lights everyone. */
    highlight: number[] | null;
    /** The plan's trait tallies: a summon wears its trait's tier. */
    tallies: TraitTally[];
    /** The champions ringed in gold. */
    selected: ReadonlySet<string>;
    /** The unit ids ticked off this match: the shop has stopped marking them. */
    done?: ReadonlySet<string>;
    /** Who holds what. */
    items?: ReadonlyMap<string, readonly string[]>;
    /** The champions the player's own board has: each wears a tick. */
    owned?: ReadonlyMap<string, unknown>;
    /** The champions who sit out, shown faint. */
    sits?: ReadonlySet<number>;
    /** Who isn't on the plan's board yet, and where each comes from. */
    joins?: ReadonlyMap<string, 'buy' | 'bench'>;
    /** Nothing moves, comes or goes. */
    fixed?: boolean;
  }>();

  /** The largest hex width, and the gap between hexes, px. */
  const MAX_HEX = 96;
  const GAP = 4;

  const emit = defineEmits<{
    place: [index: number, hex: Hex];
    swap: [a: number, b: number];
    placeSummon: [index: number, hex: Hex];
    remove: [index: number];
    /** A unit clicked without a drag. */
    select: [index: number];
    /** A ticked-off champion's tick clicked: mark it in the shop again. */
    resume: [unitId: string];
  }>();

  const icons = useIcons();
  const wrap = ref<HTMLElement | null>(null);
  const boardEl = ref<HTMLElement | null>(null);
  const width = ref(500);
  let observer: ResizeObserver | null = null;
  onMounted(() => {
    // Width only, a frame later: resizing the board changes the wrap's height, which must not
    // feed back into the same observer pass.
    observer = new ResizeObserver(([e]) => {
      const w = Math.round(e.contentRect.width);
      if (w !== width.value) requestAnimationFrame(() => (width.value = w));
    });
    if (wrap.value) observer.observe(wrap.value);
  });
  onBeforeUnmount(() => observer?.disconnect());

  const g = computed<Geometry>(() => {
    // The odd rows sit half a hex over, so the board is half a hex wider than its columns.
    const w = Math.max(30, Math.min(MAX_HEX, (width.value + GAP) / (BOARD_COLS + 0.5) - GAP));
    return geometry(Math.floor(w), GAP);
  });

  const cells = computed(() => {
    const out: { hex: Hex; key: number; x: number; y: number }[] = [];
    for (let row = 0; row < BOARD_ROWS; row++)
      for (let col = 0; col < BOARD_COLS; col++) {
        const o = hexOrigin(g.value, { row, col });
        out.push({ hex: { row, col }, key: hexKey({ row, col }), ...o });
      }
    return out;
  });

  /** Stable keys across moves: the unit id and which copy it is. */
  const keyed = computed(() => {
    const keys = unitKeys(props.units);
    return props.units.map((u, i) => {
      const unit = props.index.unit(u.unit_id);
      return {
        i,
        u,
        key: keys[i],
        unit,
        cost: unit?.cost ?? 1,
        name: unit?.name ?? u.unit_id,
        src: icons.unit(u.unit_id, unit?.icon ?? null),
        traits: (unit?.traits ?? []).map((id) => ({
          id,
          src: icons.trait(id, props.index.trait(id)?.icon ?? null),
        })),
      };
    });
  });
  const placed = computed(() => keyed.value.filter((k) => k.u.hex));
  const summonTokens = computed(() =>
    props.summons.flatMap((s, i) => {
      if (!s.hex) return [];
      const cs = props.index.summon(s.summon_id);
      const name = cs?.name ?? s.summon_id;
      const instrument = cs?.empowers_adjacent ?? false;
      const src = bundledArt(s.summon_id) ?? (cs ? icons.trait(cs.trait_id, cs.icon) : null);
      // Its trait's tier is the frame's colour.
      const tally = cs ? props.tallies.find((t) => t.trait.id === cs.trait_id) : undefined;
      const frame = styleVar(tally?.style ?? 0);
      return [
        { i, key: s.summon_id, hex: s.hex, name, src, instrument, traitId: cs?.trait_id, frame },
      ];
    })
  );
  const lit = computed(() => (props.highlight ? new Set(props.highlight) : null));

  // Tooltips (tips.ts): a champion's over its hex, a trait's over one of its badges. None while
  // something is dragged.
  function busy() {
    return !!drag.value || !!rosterAim.value;
  }
  function unitEnter(unitId: string, e: PointerEvent) {
    if (!busy()) tips.enter({ kind: 'unit', id: unitId, build: true }, e.currentTarget as Element);
  }
  function badgeEnter(traitId: string, e: PointerEvent) {
    if (!busy()) tips.enter({ kind: 'trait', id: traitId }, e.currentTarget as Element);
  }
  /** Off a badge, still on its champion: back to the champion's tooltip. */
  function badgeLeave(unitId: string, e: PointerEvent) {
    const unit = (e.currentTarget as Element).closest('.unit');
    const back = e.relatedTarget instanceof Node && unit?.contains(e.relatedTarget);
    if (back && !busy()) tips.enter({ kind: 'unit', id: unitId, build: true }, unit, true);
    else tips.leave();
  }

  /** The Idol's tooltip is its trait's: what each tier adds, the reached ones lit. Instruments
   * go without one. */
  function summonEnter(t: (typeof summonTokens.value)[number], e: PointerEvent) {
    if (!t.instrument && t.traitId && !busy())
      tips.enter({ kind: 'trait', id: t.traitId }, e.currentTarget as Element);
  }

  /** Where each instrument stands as drawn: following a drag or a drop not yet confirmed. */
  function drawnHex(t: (typeof summonTokens.value)[number]): Hex {
    const d = drag.value;
    if (d && d.moved && d.key === t.key && d.target && d.verdict !== 'bad') return d.target;
    return shownHex(t.key, t.hex);
  }

  /** Hex key → how many instruments empower it. */
  const reach = computed(() => {
    const out = new Map<number, number>();
    for (const t of summonTokens.value) {
      if (!t.instrument) continue;
      for (const n of neighbours(drawnHex(t))) out.set(hexKey(n), (out.get(hexKey(n)) ?? 0) + 1);
    }
    return out;
  });

  function reachClass(key: number): string {
    const n = reach.value.get(key) ?? 0;
    return n > 1 ? 'reach both' : n ? 'reach' : '';
  }

  /** Whether a unit stands on a hex an instrument empowers. */
  function empowered(k: (typeof placed.value)[number]): boolean {
    return reach.value.has(hexKey(shownHex(k.key, k.u.hex!)));
  }

  // -------------------------------------------------------------------------------------------
  // Dragging

  interface Drag {
    /** A plan unit's index, or a summon's when `summon`. */
    i: number;
    summon: boolean;
    /** What is dragged, as `keyed`'s key or the summon id (no two alike), to find it again if the
     * board changes. */
    key: string;
    pointerId: number;
    startX: number;
    startY: number;
    moved: boolean;
    /** Where the unit's top-left starts, in board coordinates. */
    originX: number;
    originY: number;
    target: Hex | null;
    verdict: 'place' | 'swap' | 'bad' | 'none';
    swapWith: number | null;
    /** The CSS zoom over the board: pointer and client-rect distances are divided by it to get
     * board coordinates (the panel zooms its page to the game's size). */
    zoom: number;
  }

  // Changes only when the drag starts, ends or aims elsewhere: the board re-renders then, while
  // the token itself follows the pointer straight through its `translate`, which Vue never sets.
  const drag = ref<Drag | null>(null);
  /** The dragged token's element. */
  let held: HTMLElement | null = null;

  /** Ends the drag: the token glides from where it floats to wherever it's drawn next. */
  function letGo() {
    held?.style.removeProperty('translate');
    held = null;
    drag.value = null;
  }

  /** A drop sent to Rust: drawn at its new hex until the next state arrives. */
  const pending = ref<{ key: string; hex: Hex } | null>(null);
  let pendingTimer = 0;
  watch(
    () => [props.units, props.summons],
    () => {
      pending.value = null;
      clearTimeout(pendingTimer);
      // A new board mid-drag (a key press, another plan): follow what is dragged to its new
      // index, or drop the drag when it's gone, so the drop never lands on another unit.
      const d = drag.value;
      if (!d) return;
      const i = followDrag(props.units, props.summons, d.summon, d.key);
      if (i < 0) letGo();
      else d.i = i;
    }
  );

  function onPointerDown(e: PointerEvent, i: number, summon = false) {
    if (e.button !== 0) return;
    const el = e.currentTarget as HTMLElement;
    const board = clientRect(boardEl.value!);
    const r = clientRect(el);
    el.setPointerCapture(e.pointerId);
    letGo();
    held = el;
    const zoom = cssZoom(boardEl.value!);
    drag.value = {
      i,
      summon,
      key: summon ? props.summons[i].summon_id : keyed.value[i].key,
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      moved: false,
      originX: (r.left - board.left) / zoom,
      originY: (r.top - board.top) / zoom,
      target: null,
      verdict: 'none',
      swapWith: null,
      zoom,
    };
  }

  function onPointerMove(e: PointerEvent) {
    const d = drag.value;
    if (!d || e.pointerId !== d.pointerId || props.fixed) return;
    const dx = (e.clientX - d.startX) / d.zoom;
    const dy = (e.clientY - d.startY) / d.zoom;
    if (!d.moved && Math.hypot(dx, dy) * d.zoom < DRAG_THRESHOLD) return;
    d.moved = true;
    if (held) held.style.translate = `${dx}px ${dy}px`;
    judge(d, dx, dy);
  }

  /** Works out what dropping here, (dx, dy) from the start, would do. */
  function judge(d: Drag, dx: number, dy: number) {
    const geo = g.value;
    // The unit's centre, where it now floats.
    const cx = d.originX + dx + geo.w / 2;
    const cy = d.originY + dy + geo.h / 2;
    const j = judgeMove(props.units, props.summons, geo, d.i, d.summon, cx, cy);
    // The same hex again keeps its object: a new one would re-render the board every move.
    if (d.target && j.target && sameHex(d.target, j.target)) j.target = d.target;
    Object.assign(d, j);
  }

  function onPointerUp(e: PointerEvent) {
    const d = drag.value;
    if (!d || e.pointerId !== d.pointerId) return;
    letGo();
    if (!d.moved) {
      if (!d.summon) emit('select', d.i);
      return;
    }
    if (d.verdict === 'place' && d.target) {
      pending.value = { key: d.key, hex: d.target };
      pendingTimer = window.setTimeout(() => (pending.value = null), 600);
      if (d.summon) emit('placeSummon', d.i, d.target);
      else emit('place', d.i, d.target);
    } else if (d.verdict === 'swap' && d.swapWith !== null) emit('swap', d.i, d.swapWith);
  }

  function onPointerCancel() {
    letGo();
  }

  /** Whether the unit (or summon) with this key is the one being dragged. */
  /** Its items have the foot, where its tick would be. */
  const ticksAbove = (id: string) => !!props.done?.has(id) && !!props.items?.get(id)?.length;

  function lifted(key: string) {
    const d = drag.value;
    return !!d && d.moved && d.key === key;
  }

  /** Where a unit (or summon) stands as shown: at its drop while Rust confirms it. */
  function shownHex(key: string, hex: Hex): Hex {
    const p = pending.value;
    return p && p.key === key ? p.hex : hex;
  }

  /** A token's box on the board; a drag moves it from there by its `translate`. */
  function tokenStyle(key: string, hex: Hex) {
    const { x, y } = hexOrigin(g.value, shownHex(key, hex));
    return {
      width: `${g.value.w}px`,
      height: `${g.value.h}px`,
      transform: `translate(${x}px, ${y}px)${lifted(key) ? ' scale(1.06)' : ''}`,
    };
  }

  function summonStyle(t: (typeof summonTokens.value)[number]) {
    return { ...tokenStyle(t.key, t.hex), ...(t.frame ? { '--c': t.frame } : {}) };
  }

  function unitStyle(k: (typeof placed.value)[number]) {
    return { ...tokenStyle(k.key, k.u.hex!), '--c': costVar(k.cost) };
  }

  // -------------------------------------------------------------------------------------------
  // A champion dragged in from the roster (rosterDrag.ts): aim it at the hex under the pointer.
  // A unit standing there gets bumped (Rust auto-places it), so only the board's edge says no.

  watch(
    () => {
      const r = rosterDrag.state.value;
      return r?.moved ? [r.x, r.y, props.units] : null;
    },
    () => {
      const r = rosterDrag.state.value;
      if (!r?.moved || !boardEl.value || props.fixed) return;
      const box = clientRect(boardEl.value);
      rosterDrag.aim(aimRosterDrop(props.units, g.value, r, box, r.zoom));
    }
  );

  /** The roster drag's aim, when it's over the board. */
  const rosterAim = computed(() => {
    const t = rosterDrag.target.value;
    return t.hex ? { ...t, hex: t.hex } : null;
  });

  /** Hex key → how the drag in progress (from the roster or on the board) would land there. */
  const targetCells = computed(() => {
    const out = new Map<number, string>();
    const ra = rosterAim.value;
    if (ra) return out.set(hexKey(ra.hex), ra.verdict === 'bump' ? 'swap' : ra.verdict);
    const d = drag.value;
    if (!d || !d.moved || !d.target) return out;
    if (!d.summon && !props.units[d.i]) return out;
    return out.set(hexKey(d.target), d.verdict);
  });

  function onContext(e: MouseEvent, i: number) {
    e.preventDefault();
    if (!props.fixed) emit('remove', i);
  }
</script>

<template>
  <div
    ref="wrap"
    class="board-wrap"
    :class="{ dragging: drag?.moved || !!rosterAim, small: g.w < 64, tiny: g.w < 50, fixed }"
    :style="{ '--hex-w': `${g.w}px`, '--hex-h': `${g.h}px` }"
  >
    <div ref="boardEl" class="board" :style="{ width: `${g.width}px`, height: `${g.height}px` }">
      <div
        v-for="c in cells"
        :key="c.key"
        class="cell"
        :class="[reachClass(c.key), targetCells.get(c.key) ?? '', { front: c.hex.row < 2 }]"
        :style="{ transform: `translate(${c.x}px, ${c.y}px)` }"
      />
      <div
        v-for="k in placed"
        :key="k.key"
        class="unit"
        :class="{
          prismatic: k.cost === 7,
          dim: (lit && !lit.has(k.i)) || sits?.has(k.i),
          lit: lit && lit.has(k.i),
          empowered: !lifted(k.key) && empowered(k),
          lifted: lifted(k.key),
          bumped: rosterAim?.bumps.includes(k.i),
          selected: selected.has(k.u.unit_id),
        }"
        :style="unitStyle(k)"
        @pointerenter="unitEnter(k.u.unit_id, $event)"
        @pointerleave="tips.leave()"
        @pointerdown="onPointerDown($event, k.i)"
        @pointermove="onPointerMove"
        @pointerup="onPointerUp"
        @pointercancel="onPointerCancel"
        @contextmenu="onContext($event, k.i)"
      >
        <div class="ring" />
        <div class="frame hex-frame">
          <div class="portrait hex-face">
            <Art :src="k.src" :label="k.name" />
            <span v-if="k.traits.length" class="badges">
              <span
                v-for="t in k.traits"
                :key="t.id"
                class="glyph"
                @pointerenter="badgeEnter(t.id, $event)"
                @pointerleave="badgeLeave(k.u.unit_id, $event)"
                ><img v-if="t.src" :src="t.src" alt="" draggable="false"
              /></span>
            </span>
            <span class="nameplate" :class="{ long: k.name.length > 10 }">{{ k.name }}</span>
          </div>
        </div>
        <span
          v-if="index.unlockable.has(k.u.unit_id) && !ticksAbove(k.u.unit_id)"
          class="lock-badge"
          ><Lock
        /></span>
        <span v-if="joins?.has(k.u.unit_id)" class="join-badge" :class="joins.get(k.u.unit_id)">{{
          joins.get(k.u.unit_id)
        }}</span>
        <span v-if="owned?.has(k.u.unit_id)" class="owned-badge" title="On your board"
          ><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8.5l3 3 6-7" /></svg
        ></span>
        <span v-if="items?.get(k.u.unit_id)?.length" class="holds">
          <Face
            v-for="(id, n) in items.get(k.u.unit_id)"
            :id="id"
            :key="n"
            :index="index"
            @pointerdown.stop
          />
        </span>
        <button
          v-if="done?.has(k.u.unit_id)"
          class="done-badge"
          :class="{ above: ticksAbove(k.u.unit_id) }"
          title="Not highlighted this match. Click to highlight it again."
          :aria-label="`Highlight ${k.name} in the shop again`"
          @pointerdown.stop
          @click="emit('resume', k.u.unit_id)"
        >
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8.5l3 3 6-7" /></svg>2★
        </button>
      </div>
      <div
        v-for="t in summonTokens"
        :key="`summon:${t.key}`"
        class="unit summon"
        :class="{ lifted: lifted(t.key), dim: !!lit, instrument: t.instrument }"
        :style="summonStyle(t)"
        @pointerenter="summonEnter(t, $event)"
        @pointerleave="tips.leave()"
        @pointerdown="onPointerDown($event, t.i, true)"
        @pointermove="onPointerMove"
        @pointerup="onPointerUp"
        @pointercancel="onPointerCancel"
        @contextmenu.prevent
      >
        <div class="frame hex-frame">
          <div class="portrait hex-face">
            <Art :src="t.src" :label="t.name" />
            <span v-if="!t.instrument" class="nameplate">{{ t.name }}</span>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
  .board-wrap {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    width: 100%;
    touch-action: none;
  }

  .board {
    position: relative;
    flex: none;
  }

  .cell,
  .unit {
    position: absolute;
    left: 0;
    top: 0;
  }

  .cell {
    width: var(--hex-w);
    height: var(--hex-h);
    clip-path: var(--hex-clip);
    background: #1a212b;
    transition: background-color 80ms;
  }

  /* A fast drag crosses hexes quicker than they fade: every frame would redraw them. */
  .dragging .cell {
    transition: none;
  }

  .cell::after {
    content: '';
    position: absolute;
    inset: 1px;
    clip-path: var(--hex-clip);
    background: linear-gradient(180deg, #121821, #0f141b);
  }

  .cell.front::after {
    background: linear-gradient(180deg, #141a24, #10161e);
  }

  /* An instrument's reach: sea blue, stronger where two overlap. Drop targets below win. */
  .cell.reach {
    background: rgba(56, 189, 248, 0.45);
  }

  .cell.reach::after {
    background: linear-gradient(180deg, #132636, #101e2b);
  }

  .cell.reach.both {
    background: rgba(56, 189, 248, 0.75);
  }

  .cell.reach.both::after {
    background: linear-gradient(180deg, #173246, #132838);
  }

  .cell.place,
  .cell.swap {
    background: var(--accent);
  }

  .cell.place::after,
  .cell.swap::after {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }

  .cell.bad {
    background: var(--low);
  }

  .cell.bad::after {
    background: rgba(248, 113, 113, 0.12);
  }

  /* The box is a rectangle and neighbours' boxes overlap at the hex tips: only the clipped hex
     takes the pointer, so a click lands on the hex it is drawn in. */
  .unit {
    pointer-events: none;
    cursor: grab;
    transition:
      transform 110ms cubic-bezier(0.2, 0.7, 0.3, 1),
      translate 110ms cubic-bezier(0.2, 0.7, 0.3, 1),
      opacity 110ms,
      filter 110ms;
    animation: pop 120ms cubic-bezier(0.2, 0.7, 0.3, 1);
    z-index: 1;
  }

  @keyframes pop {
    from {
      opacity: 0;
      scale: 0.82;
    }
  }

  /* On its own layer, so following the pointer only moves it: the portrait and its shadow aren't
     redrawn each frame, on a GPU the game is already filling. */
  .unit.lifted {
    transition: none;
    will-change: transform, translate;
    cursor: grabbing;
    z-index: 5;
  }

  /* Its shadow, drawn once into its layer: a drop-shadow filter is blurred again every frame. */
  .unit.lifted::before {
    content: '';
    position: absolute;
    inset: 14% 10%;
    border-radius: 45%;
    box-shadow: 0 8px 16px 8px rgba(0, 0, 0, 0.6);
  }

  /* About to step aside for a champion dropped from the roster. */
  .unit.bumped {
    opacity: 0.35;
    scale: 0.9;
  }

  .unit.dim {
    opacity: 0.28;
    filter: saturate(0.4);
  }

  .ring,
  .frame,
  .portrait {
    position: absolute;
    clip-path: var(--hex-clip);
  }

  .ring {
    inset: -3px;
    background: var(--accent);
    opacity: 0;
    transition: opacity 90ms;
  }

  .unit.empowered .ring {
    opacity: 0.85;
    background: #38bdf8;
  }

  /* An unlockable champion: a padlock on the hex's top tip. */
  .lock-badge {
    position: absolute;
    left: 50%;
    top: -5px;
    transform: translateX(-50%);
    z-index: 2;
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
    position: absolute;
    left: 50%;
    bottom: -4px;
    transform: translateX(-50%);
    z-index: 2;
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

  .done-badge svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .fixed .unit {
    cursor: pointer;
  }

  /* What it holds, over the hex's bottom tip. */
  .holds {
    position: absolute;
    left: 50%;
    bottom: -7px;
    z-index: 2;
    display: flex;
    transform: translateX(-50%);
    pointer-events: auto;
  }

  .holds .face {
    width: 21px;
    height: 21px;
    border: 1px solid #050a10;
  }

  .owned-badge {
    position: absolute;
    left: 50%;
    top: -6px;
    z-index: 2;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--picked);
    color: var(--picked-ink);
    transform: translateX(-50%);
  }

  .join-badge {
    position: absolute;
    left: 50%;
    bottom: -5px;
    z-index: 2;
    padding: 0 6px;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 10px;
    font-weight: 800;
    line-height: 15px;
    text-transform: uppercase;
    transform: translateX(-50%);
  }

  .join-badge.buy {
    background: var(--picked);
    color: var(--picked-ink);
  }

  .owned-badge svg {
    width: 13px;
    height: 13px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .unit.lit .ring {
    opacity: 0.55;
    background: #f5e7b8;
  }

  .unit.selected .ring {
    opacity: 1;
    background: var(--gold-bright);
  }

  .frame {
    pointer-events: auto;
  }

  /* The champion's name across the lower hex, cream on a dark band, so the portrait reads through. */
  .nameplate {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 19%;
    padding: 0 12%;
    overflow: hidden;
    background: rgba(4, 7, 11, 0.74);
    color: #fff;
    text-shadow: 0 1px 1px rgba(0, 0, 0, 0.9);
    font-size: 11px;
    font-weight: 700;
    line-height: 16px;
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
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

  .small .badges,
  .tiny .nameplate {
    display: none;
  }

  .small .nameplate {
    bottom: 25%;
    font-size: 9px;
    line-height: 13px;
  }

  .dragging .glyph {
    cursor: inherit;
  }

  /* A summon: a unit frame in its trait's tier colour (--c), stone before it has one. */
  .summon {
    --c: #8a8378;
  }

  /* An instrument: sea blue, its trait's glyph small in the middle. */
  .instrument .frame {
    background: linear-gradient(160deg, #7dd3fc, #0e7490);
  }

  .instrument .portrait {
    display: grid;
    place-items: center;
    background: radial-gradient(circle at 50% 45%, #12324a, #081521);
  }

  .instrument .portrait :deep(.art) {
    width: 56%;
    height: 56%;
    transform: none;
    object-fit: contain;
  }
</style>
