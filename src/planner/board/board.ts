// The 4×7 board's rules and geometry, as pure functions: whether a hex is free, which hexes
// neighbour it, and where each hex sits on screen. Every unit stands on one hex, Baron Nashor
// too (he takes two team slots, not two hexes). Rust owns the real
// rules (crates/planner); the board uses these to draw and to aim drops. Auto-placement, which
// only the mock bridge needs, is in mockBoard.ts.
import type { Hex, PlanSummon, PlanUnit } from '../contract/types';
import { BOARD_COLS, BOARD_ROWS } from '../contract/types';

export const hexKey = (h: Hex) => h.row * BOARD_COLS + h.col;

/** Every hex, in the order of their keys. */
export const HEXES: readonly Hex[] = Array.from({ length: BOARD_ROWS * BOARD_COLS }, (_, key) => ({
  row: Math.floor(key / BOARD_COLS),
  col: key % BOARD_COLS,
}));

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

/** Which of `hexes` has its box nearest to one with its top-left corner here, and how far it is. */
function nearest(g: Geometry, hexes: readonly Hex[], x: number, y: number) {
  let best: { hex: Hex; far: number } | null = null;
  for (const hex of hexes) {
    const o = hexOrigin(g, hex);
    const far = Math.hypot(o.x - x, o.y - y);
    if (!best || far < best.far) best = { hex, far };
  }
  return best;
}

/** The hex at a point in board coordinates, or null when it's off the board. */
export function hexAt(g: Geometry, x: number, y: number): Hex | null {
  const near = nearest(g, HEXES, x - g.w / 2, y - g.h / 2);
  // Inside the hex's inscribed circle, plus a little slack so drops between hexes still land.
  return near && near.far <= (g.w + g.gap) * 0.62 ? near.hex : null;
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
    const free = HEXES.filter((h) => !taken.has(hexKey(h)));
    const { x, y } = hexOrigin(g, want);
    const hex = nearest(g, free, x, y)?.hex ?? null;
    if (hex) taken.add(hexKey(hex));
    out.push({ unit_id, hex });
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

/** What letting go of a unit or a summon would do. */
export type Move =
  | { verdict: 'place'; target: Hex }
  /** It trades hexes with the unit at `with`. */
  | { verdict: 'swap'; target: Hex; with: number }
  /** It can't go there. */
  | { verdict: 'bad'; target: Hex }
  /** It goes back: it's off the hexes, or over its own. */
  | { verdict: 'none'; target: Hex | null };

/** A unit's centre, in board pixels. */
interface Point {
  x: number;
  y: number;
}

/** What dropping unit `i` with its centre here would do. */
export function judgeUnit(units: readonly PlanUnit[], g: Geometry, i: number, at: Point): Move {
  const target = hexAt(g, at.x, at.y);
  const own = units[i].hex;
  if (!target || (own && sameHex(own, target))) return { verdict: 'none', target };
  const other = occupancy(units).get(hexKey(target));
  if (other === undefined) return { verdict: 'place', target };
  // The two trade hexes (crates/planner's Swap), which always fit: both are on the board.
  return own ? { verdict: 'swap', target, with: other } : { verdict: 'bad', target };
}

/** The same for summon `i`, which only moves to a hex free of units and other summons. */
export function judgeSummon(
  units: readonly PlanUnit[],
  summons: readonly PlanSummon[],
  g: Geometry,
  i: number,
  at: Point
): Move {
  const target = hexAt(g, at.x, at.y);
  if (!target) return { verdict: 'none', target };
  const there = summons.findIndex((s) => s.hex && sameHex(s.hex, target));
  if (occupancy(units).has(hexKey(target)) || (there >= 0 && there !== i))
    return { verdict: 'bad', target };
  return { verdict: there === i ? 'none' : 'place', target };
}
