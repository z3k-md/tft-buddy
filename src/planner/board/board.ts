// The 4×7 board's rules and geometry, as pure functions: whether a hex is free, which hexes
// neighbour it, and where each hex sits on screen. Every unit stands on one hex, Baron Nashor
// too (he takes two team slots, not two hexes). Rust owns the real
// rules (crates/planner); the board uses these to draw and to aim drops. Auto-placement, which
// only the mock bridge needs, is in mockBoard.ts.
import type { Hex, PlanSummon, PlanUnit } from '../contract/types';
import { BOARD_COLS, BOARD_ROWS } from '../contract/types';

export const hexKey = (h: Hex) => h.row * BOARD_COLS + h.col;

export function onBoard(h: Hex): boolean {
  return h.row >= 0 && h.row < BOARD_ROWS && h.col >= 0 && h.col < BOARD_COLS;
}

/** Hex key → the plan index standing there. */
export function occupancy(units: readonly PlanUnit[]): Map<number, number> {
  const out = new Map<number, number>();
  units.forEach((u, i) => {
    if (u.hex) out.set(hexKey(u.hex), i);
  });
  return out;
}

/** Whether `hex` is on the board and free of units other than `ignore`. */
export function fits(
  units: readonly PlanUnit[],
  hex: Hex,
  ignore: readonly number[] = []
): boolean {
  if (!onBoard(hex)) return false;
  const at = occupancy(units).get(hexKey(hex));
  return at === undefined || ignore.includes(at);
}

/**
 * The hexes next to `hex` on the board (crates/planner `neighbours`): two on its row, two above
 * and two below. Rows 1 and 3 sit half a hex right, so an odd row's neighbours above and below
 * are at col and col + 1, an even row's at col - 1 and col.
 */
export function neighbours(hex: Hex): Hex[] {
  const shift = hex.row % 2;
  const { row, col } = hex;
  return [
    { row, col: col - 1 },
    { row, col: col + 1 },
    { row: row - 1, col: col - 1 + shift },
    { row: row - 1, col: col + shift },
    { row: row + 1, col: col - 1 + shift },
    { row: row + 1, col: col + shift },
  ].filter(onBoard);
}

// ---------------------------------------------------------------------------------------------
// Geometry: pointy-top hexes, rows 1 and 3 shifted half a hex right, row 0 at the top.

export interface Geometry {
  /** Hex width (flat side to flat side) in px. */
  w: number;
  /** Hex height (point to point). */
  h: number;
  /** Gap between neighbouring hexes. */
  gap: number;
  /** Vertical distance between rows. */
  pitch: number;
  /** The whole board. */
  width: number;
  height: number;
}

export function geometry(w: number, gap: number): Geometry {
  const h = w * 1.1547;
  const pitch = h * 0.75 + gap * 0.866;
  return {
    w,
    h,
    gap,
    pitch,
    width: (BOARD_COLS + 0.5) * (w + gap) - gap,
    height: pitch * (BOARD_ROWS - 1) + h,
  };
}

/** The top-left corner of a hex's box. */
export function hexOrigin(g: Geometry, h: Hex): { x: number; y: number } {
  const shift = h.row % 2 === 1 ? (g.w + g.gap) / 2 : 0;
  return { x: h.col * (g.w + g.gap) + shift, y: h.row * g.pitch };
}

/** The hex nearest a point in board coordinates, or null when it's off the board. */
export function hexAt(g: Geometry, x: number, y: number): Hex | null {
  let best: Hex | null = null;
  let bestD = Infinity;
  for (let row = 0; row < BOARD_ROWS; row++) {
    for (let col = 0; col < BOARD_COLS; col++) {
      const o = hexOrigin(g, { row, col });
      const dx = x - (o.x + g.w / 2);
      const dy = y - (o.y + g.h / 2);
      const d = dx * dx + dy * dy;
      if (d < bestD) {
        bestD = d;
        best = { row, col };
      }
    }
  }
  // Inside the hex's inscribed circle, plus a little slack so drops between hexes still land.
  const r = (g.w + g.gap) * 0.62;
  return bestD <= r * r ? best : null;
}

export function sameHex(a: Hex, b: Hex) {
  return a.row === b.row && a.col === b.col;
}

/** The units with `joining` among them, each on the free hex nearest the one it wants. */
export function withJoining(
  units: readonly PlanUnit[],
  summons: readonly PlanSummon[],
  joining: readonly PlanUnit[]
): PlanUnit[] {
  const g = geometry(1, 0);
  const taken = new Set([...units, ...summons].flatMap((u) => (u.hex ? [hexKey(u.hex)] : [])));
  const out = [...units];
  for (const { unit_id, hex: want } of joining) {
    if (!want) continue;
    const at = hexOrigin(g, want);
    let best: Hex | null = null;
    let nearest = Infinity;
    for (let row = 0; row < BOARD_ROWS; row++)
      for (let col = 0; col < BOARD_COLS; col++) {
        const o = hexOrigin(g, { row, col });
        const far = Math.hypot(o.x - at.x, o.y - at.y);
        if (far < nearest && !taken.has(hexKey({ row, col })))
          [best, nearest] = [{ row, col }, far];
      }
    if (best) taken.add(hexKey(best));
    out.push({ unit_id, hex: best });
  }
  return out;
}

/** Each unit's key, stable across moves: its id and which copy of that unit it is. */
export function unitKeys(units: readonly PlanUnit[]): string[] {
  const seen = new Map<string, number>();
  return units.map((u) => {
    const n = seen.get(u.unit_id) ?? 0;
    seen.set(u.unit_id, n + 1);
    return `${u.unit_id}#${n}`;
  });
}

/**
 * Where a dragged unit or summon is on a new board, by its key (a `unitKeys` key or the
 * summon id), or -1 when it is gone, so a drop never lands on another unit.
 */
export function followDrag(
  units: readonly PlanUnit[],
  summons: readonly PlanSummon[],
  summon: boolean,
  key: string
): number {
  return summon ? summons.findIndex((s) => s.summon_id === key) : unitKeys(units).indexOf(key);
}

/** A unit clicked on the board: its plan index, id and hex. */
export interface Selected {
  i: number;
  id: string;
  hex: Hex | null;
}

/** The selected copy after an edit: the one still where it stood, else the one at its index (it
 * moved), else any copy; null when the champion is gone. */
export function followSelected(units: readonly PlanUnit[], s: Selected): Selected | null {
  const { id, hex } = s;
  const same = units.map((u) => u.unit_id === id);
  let i = units.findIndex((u, j) => same[j] && !!hex && !!u.hex && sameHex(u.hex, hex));
  if (i < 0) i = same[s.i] ? s.i : same.indexOf(true);
  return i < 0 ? null : { i, id, hex: units[i].hex };
}

// ---------------------------------------------------------------------------------------------
// Drops: what letting go here would do. The board draws the answer under the pointer; Rust
// makes the real move.

/** A champion dragged in from the roster, aimed at the board. */
export interface RosterAim {
  /** Where it would land. */
  hex: Hex | null;
  /** place: a free hex; bump: the unit there steps aside; none: off the board. */
  verdict: 'place' | 'bump' | 'none';
  /** Plan indices a drop would bump: the unit standing there, if any. */
  bumps: number[];
}

/**
 * Aims a champion dragged in from the roster. `pointer` and `board` (the board's top-left) are
 * client pixels, divided by `zoom` (the CSS zoom over the board) to get board pixels. Units
 * standing there get bumped (Rust auto-places them).
 */
export function aimRosterDrop(
  units: readonly PlanUnit[],
  g: Geometry,
  pointer: { x: number; y: number },
  board: { left: number; top: number },
  zoom: number
): RosterAim {
  const hex = hexAt(g, (pointer.x - board.left) / zoom, (pointer.y - board.top) / zoom);
  if (!hex) return { hex, verdict: 'none', bumps: [] };
  const at = occupancy(units).get(hexKey(hex));
  return at === undefined
    ? { hex, verdict: 'place', bumps: [] }
    : { hex, verdict: 'bump', bumps: [at] };
}

/** A unit (or summon) moved on the board. */
export interface MoveJudgment {
  /** Where it would land: for a swap, the other unit's hex (a swap trades origin hexes). */
  target: Hex | null;
  /** place: a free hex; swap: trades hexes with `swapWith`; bad: it can't go there; none: a
   * drop puts it back. */
  verdict: 'place' | 'swap' | 'bad' | 'none';
  swapWith: number | null;
}

/**
 * Works out what dropping unit `i` (or summon `i`, when `summon`) with its centre at (x, y),
 * board pixels, would do.
 */
export function judgeMove(
  units: readonly PlanUnit[],
  summons: readonly PlanSummon[],
  g: Geometry,
  i: number,
  summon: boolean,
  x: number,
  y: number
): MoveJudgment {
  const hex = hexAt(g, x, y);
  if (summon) {
    // A summon only moves, onto a hex free of units and other summons.
    if (!hex) return { target: null, verdict: 'none', swapWith: null };
    const own = summons[i]?.hex;
    const held =
      occupancy(units).has(hexKey(hex)) ||
      summons.some((s, j) => j !== i && s.hex && sameHex(s.hex, hex));
    return {
      target: hex,
      verdict: held ? 'bad' : own && sameHex(own, hex) ? 'none' : 'place',
      swapWith: null,
    };
  }
  const pu = units[i];
  if (hex) {
    const j = occupancy(units).get(hexKey(hex));
    if (j === undefined || j === i)
      return {
        target: hex,
        verdict: pu.hex && sameHex(pu.hex, hex) ? 'none' : 'place',
        swapWith: null,
      };
    // The two trade hexes (crates/planner's Swap), which always fit: both are on the board.
    return pu.hex
      ? { target: hex, verdict: 'swap', swapWith: j }
      : { target: hex, verdict: 'bad', swapWith: null };
  }
  // Off the hexes: the drop puts it back (right-click removes).
  return { target: null, verdict: 'none', swapWith: null };
}
