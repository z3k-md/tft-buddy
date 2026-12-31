// A unit or a summon dragged over the board: moved, or dropped on another unit to swap. A drop off
// the hexes puts it back, and a press that doesn't drag is a click.
import { computed, ref, watch, type Ref } from 'vue';
import { judgeSummon, judgeUnit, sameHex, unitKeys, type Geometry, type Move } from './board';
import type { Hex, PlanEdit, PlanSummon, PlanUnit } from '../contract/types';
import { DRAG_THRESHOLD } from '../parts/rosterDrag';
import { clientRect, cssZoom } from '../../ui/zoom';

/** How long a drop is drawn at its new hex when no new state comes, ms. */
const UNCONFIRMED = 600;

export interface Token {
  of: 'unit' | 'summon';
  /** Its place in the plan's units, or in its summons. */
  i: number;
  /** A `unitKeys` key or the summon's id, to find it again when the board changes: no two on a
   * board are alike. */
  key: string;
}

interface Drag extends Token {
  pointerId: number;
  startX: number;
  startY: number;
  /** Past the threshold: a click until then. */
  moved: boolean;
  /** Where the token's top-left starts, in board coordinates. */
  originX: number;
  originY: number;
  /** What dropping it here would do. */
  move: Move;
  /** The CSS zoom over the board: pointer and client-rect distances are divided by it to get
   * board coordinates (the panel zooms its page to the game's size). */
  zoom: number;
}

export function useTokenDrag(options: {
  board: Readonly<Ref<HTMLElement | null>>;
  geometry: Readonly<Ref<Geometry>>;
  units: Readonly<Ref<readonly PlanUnit[]>>;
  summons: Readonly<Ref<readonly PlanSummon[]>>;
  /** Nothing moves; a click is still one. */
  fixed: Readonly<Ref<boolean>>;
  edit: (change: PlanEdit) => void;
  click: (token: Token) => void;
}) {
  const { board, geometry, units, summons, fixed, edit, click } = options;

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
  let pendingTimer: ReturnType<typeof setTimeout> | undefined;

  watch([units, summons], ([units, summons]) => {
    pending.value = null;
    clearTimeout(pendingTimer);
    // A new board mid-drag (a key press, another plan): follow what is dragged to its new index,
    // or drop the drag when it's gone, so the drop never lands on another unit.
    const d = drag.value;
    if (!d) return;
    const i = (d.of === 'unit' ? unitKeys(units) : summons.map((s) => s.summon_id)).indexOf(d.key);
    if (i < 0) letGo();
    else d.i = i;
  });

  function press(e: PointerEvent, token: Token) {
    if (e.button !== 0 || !board.value) return;
    const el = e.currentTarget as HTMLElement;
    const from = clientRect(board.value);
    const r = clientRect(el);
    const zoom = cssZoom(board.value);
    el.setPointerCapture(e.pointerId);
    letGo();
    held = el;
    drag.value = {
      ...token,
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      moved: false,
      originX: (r.left - from.left) / zoom,
      originY: (r.top - from.top) / zoom,
      move: { verdict: 'none', target: null },
      zoom,
    };
  }

  function follow(e: PointerEvent) {
    const d = drag.value;
    if (!d || e.pointerId !== d.pointerId || fixed.value) return;
    const dx = (e.clientX - d.startX) / d.zoom;
    const dy = (e.clientY - d.startY) / d.zoom;
    if (!d.moved && Math.hypot(dx, dy) * d.zoom < DRAG_THRESHOLD) return;
    d.moved = true;
    if (held) held.style.translate = `${dx}px ${dy}px`;
    const move = judge(d, dx, dy);
    // The same aim again changes nothing: a new one would re-render the board every move.
    if (!sameMove(move, d.move)) d.move = move;
  }

  /** What dropping it (dx, dy) from the start would do. */
  function judge(d: Drag, dx: number, dy: number): Move {
    const g = geometry.value;
    const centre = { x: d.originX + dx + g.w / 2, y: d.originY + dy + g.h / 2 };
    return d.of === 'unit'
      ? judgeUnit(units.value, g, d.i, centre)
      : judgeSummon(units.value, summons.value, g, d.i, centre);
  }

  function release(e: PointerEvent) {
    const d = drag.value;
    if (!d || e.pointerId !== d.pointerId) return;
    letGo();
    if (!d.moved) return click(d);
    const { i: index, move } = d;
    if (move.verdict === 'swap') edit({ kind: 'swap', a: index, b: move.with });
    if (move.verdict !== 'place') return;
    const hex = move.target;
    pending.value = { key: d.key, hex };
    pendingTimer = setTimeout(() => (pending.value = null), UNCONFIRMED);
    edit({ kind: d.of === 'unit' ? 'place' : 'place_summon', index, hex });
  }

  /** What dropping it now would do; null while nothing has been dragged anywhere. */
  const aim = computed(() => (drag.value?.moved ? drag.value.move : null));
  const lifted = (key: string) => !!aim.value && drag.value?.key === key;
  /** Where a token stands as drawn: at its drop while Rust confirms it. */
  const hexOf = (key: string, hex: Hex) => (pending.value?.key === key ? pending.value.hex : hex);

  return {
    /** The pointer is down on a token. */
    pressed: computed(() => !!drag.value),
    aim,
    lifted,
    hexOf,
    /** The same, but the one that's dragged is where dropping it would put it. */
    aimedHexOf(key: string, hex: Hex): Hex {
      const move = lifted(key) ? aim.value : null;
      return (move?.verdict !== 'bad' && move?.target) || hexOf(key, hex);
    },
    /** For `v-on`. */
    presses: (token: Token) => ({
      pointerdown: (e: PointerEvent) => press(e, token),
      pointermove: follow,
      pointerup: release,
      pointercancel: letGo,
    }),
  };
}

function sameMove(a: Move, b: Move): boolean {
  if (a.verdict !== b.verdict) return false;
  return a.target && b.target ? sameHex(a.target, b.target) : a.target === b.target;
}
