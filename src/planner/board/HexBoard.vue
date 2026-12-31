<script setup lang="ts">
  // The 4×7 board. Units sit on pointy-top hexes (row 0, the front, at the top; rows 1 and 3 half
  // a hex right), each on one, Baron Nashor too. They're dragged by useTokenDrag.ts, and a right-click
  // removes one; a champion dragged in from the roster is aimed here (rosterDrag.ts). A summon can be
  // dragged to a free hex, nothing more. An instrument tints the hexes it empowers, and the allies
  // standing there get a sea-blue ring. Every change goes out as an event: the plan only changes when
  // Rust's new state comes back.
  import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
  import {
    aimRosterDrop,
    geometry,
    hexKey,
    hexOrigin,
    neighbours,
    unitKeys,
    type Geometry,
  } from './board';
  import BoardUnit from './BoardUnit.vue';
  import type { BoardView } from './boardView';
  import type { CatalogIndex } from '../catalog';
  import { BOARD_COLS, BOARD_ROWS, type Hex, type PlanEdit } from '../contract/types';
  import { rosterDrag } from '../parts/rosterDrag';
  import SummonToken from './SummonToken.vue';
  import type { TraitTally } from '../tally';
  import { useTokenDrag } from './useTokenDrag';
  import { clientRect } from '../../ui/zoom';

  const props = defineProps<{
    index: CatalogIndex;
    view: BoardView;
    /** The traits of `view`'s units: a summon wears its trait's tier. */
    tallies: readonly TraitTally[];
    /** Where in its units to light up (a trait's contributors); null lights everyone. */
    highlight: number[] | null;
    /** The champions ringed in gold. */
    selected: ReadonlySet<string>;
    /** The champions ticked off this match. */
    done: ReadonlySet<string>;
  }>();
  const emit = defineEmits<{
    edit: [change: PlanEdit];
    /** A champion clicked without a drag. */
    ask: [unitId: string];
    /** A ticked-off champion's tick clicked: mark it in the shop again. */
    resume: [unitId: string];
  }>();

  /** The largest hex width, and the gap between hexes, px. */
  const MAX_HEX = 96;
  const GAP = 4;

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

  // ---- Who's on it ----------------------------------------------------------------------------

  const units = computed(() => props.view.units);
  const summons = computed(() => (props.view.kind === 'finish' ? [] : props.view.summons));
  /** Only the plan's own board changes: in another nothing moves, comes or goes. */
  const fixed = computed(() => props.view.kind !== 'plan');

  const { pressed, aim, lifted, hexOf, aimedHexOf, presses } = useTokenDrag({
    board: boardEl,
    geometry: g,
    units,
    summons,
    fixed,
    edit: (change) => emit('edit', change),
    click: ({ of, i }) => of === 'unit' && emit('ask', units.value[i].unit_id),
  });

  // Their listeners are made here, not in the template: a drag that aims elsewhere then renders the
  // hexes again, and only the champions it changes.
  const champions = computed(() => {
    const { view, done } = props;
    const keys = unitKeys(view.units);
    return view.units.flatMap(({ unit_id: id, hex }, i) => {
      if (!hex) return [];
      const marks = {
        id,
        items: view.kind === 'plan' ? view.items[i] : [],
        joins: view.kind === 'route' ? view.joins.get(id) : undefined,
        owned: view.kind === 'finish' && view.owned.has(id),
        done: done.has(id),
      };
      const sits = view.kind === 'route' && view.sits.has(i);
      return [{ i, key: keys[i], hex, marks, sits, on: presses({ of: 'unit', i, key: keys[i] }) }];
    });
  });
  const summoned = computed(() =>
    summons.value.flatMap(({ summon_id: key, hex }, i) => {
      if (!hex) return [];
      const instrument = props.index.summon(key)?.empowers_adjacent ?? false;
      return [{ key, hex, instrument, on: presses({ of: 'summon', i, key }) }];
    })
  );
  const lit = computed(() => (props.highlight ? new Set(props.highlight) : null));

  /** A token's box on the board; a drag moves it from there by its `translate`. */
  function boxOf(key: string, hex: Hex) {
    const { x, y } = hexOrigin(g.value, hexOf(key, hex));
    return {
      width: `${g.value.w}px`,
      height: `${g.value.h}px`,
      transform: `translate(${x}px, ${y}px)${lifted(key) ? ' scale(1.06)' : ''}`,
    };
  }

  // ---- A champion dragged in from the roster --------------------------------------------------

  // A unit standing under the pointer gets bumped (Rust auto-places it), so only the board's edge
  // says no.
  watch(
    () => {
      const r = rosterDrag.state.value;
      return r?.moved ? [r.x, r.y, units.value] : null;
    },
    () => {
      const r = rosterDrag.state.value;
      if (!r?.moved || !boardEl.value || fixed.value) return;
      rosterDrag.aim(aimRosterDrop(units.value, g.value, r, clientRect(boardEl.value), r.zoom));
    }
  );

  /** Its aim, when it's over the board. */
  const rosterAim = computed(() => {
    const t = rosterDrag.target.value;
    return t.hex ? { ...t, hex: t.hex } : null;
  });
  /** Pressed is enough: no tooltip comes up over what may be dragged. */
  const dragging = computed(() => pressed.value || !!rosterAim.value);

  // ---- The hexes ------------------------------------------------------------------------------

  /** Hex key → how many instruments empower it, from where they're drawn. */
  const reach = computed(() => {
    const out = new Map<number, number>();
    for (const { instrument, key, hex } of summoned.value)
      for (const n of instrument ? neighbours(aimedHexOf(key, hex)).map(hexKey) : [])
        out.set(n, (out.get(n) ?? 0) + 1);
    return out;
  });
  const empowered = (key: string, hex: Hex) => reach.value.has(hexKey(hexOf(key, hex)));

  /** The hex the drag in progress is over, and how it would land there. */
  const target = computed(() => {
    const roster = rosterAim.value;
    if (roster)
      return { hex: roster.hex, verdict: roster.verdict === 'bump' ? 'swap' : roster.verdict };
    return aim.value?.target ? { hex: aim.value.target, verdict: aim.value.verdict } : null;
  });

  const cells = computed(() =>
    Array.from({ length: BOARD_ROWS * BOARD_COLS }, (_, key) => {
      const hex = { row: Math.floor(key / BOARD_COLS), col: key % BOARD_COLS };
      return { key, front: hex.row < 2, ...hexOrigin(g.value, hex) };
    })
  );
  function cellClass(key: number) {
    const instruments = reach.value.get(key) ?? 0;
    const over = target.value && hexKey(target.value.hex) === key && target.value.verdict;
    return [{ reach: instruments > 0, both: instruments > 1 }, over];
  }
</script>

<template>
  <div
    ref="wrap"
    class="board-wrap"
    :class="{ dragging: !!aim || !!rosterAim, small: g.w < 64, tiny: g.w < 50, fixed }"
    :style="{ '--hex-w': `${g.w}px`, '--hex-h': `${g.h}px` }"
  >
    <div ref="boardEl" class="board" :style="{ width: `${g.width}px`, height: `${g.height}px` }">
      <div
        v-for="c in cells"
        :key="c.key"
        class="cell"
        :class="[cellClass(c.key), { front: c.front }]"
        :style="{ transform: `translate(${c.x}px, ${c.y}px)` }"
      />
      <BoardUnit
        v-for="u in champions"
        :key="u.key"
        v-bind="u.marks"
        :index="index"
        :dragging="dragging"
        :class="{
          dim: (lit && !lit.has(u.i)) || u.sits,
          lit: lit?.has(u.i),
          empowered: !lifted(u.key) && empowered(u.key, u.hex),
          lifted: lifted(u.key),
          bumped: rosterAim?.bumps.includes(u.i),
          selected: selected.has(u.marks.id),
        }"
        :style="boxOf(u.key, u.hex)"
        v-on="u.on"
        @contextmenu.prevent="fixed || emit('edit', { kind: 'remove', index: u.i })"
        @resume="emit('resume', u.marks.id)"
      />
      <SummonToken
        v-for="s in summoned"
        :id="s.key"
        :key="`summon:${s.key}`"
        :index="index"
        :tallies="tallies"
        :dragging="dragging"
        :class="{ lifted: lifted(s.key), dim: !!lit }"
        :style="boxOf(s.key, s.hex)"
        v-on="s.on"
        @contextmenu.prevent
      />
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

  .cell {
    position: absolute;
    left: 0;
    top: 0;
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
</style>
