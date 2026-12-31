// `bun test`. Board rules and geometry over the fixture catalog.
import { describe, expect, test } from 'bun:test';
import catalog from '../../../crates/planner/tests/fixtures/catalog.json';
import neighbourCases from '../../../crates/planner/tests/fixtures/neighbours.json';
import {
  aimRosterDrop,
  fits,
  geometry,
  hexAt,
  hexOrigin,
  judgeSummon,
  judgeUnit,
  neighbours,
  occupancy,
  withJoining,
} from './board';
import { CatalogIndex } from '../catalog';
import type { Catalog, Hex, PlanSummon, PlanUnit } from '../../contract';

const index = new CatalogIndex(catalog as Catalog);
const at = (unit_id: string, row: number, col: number): PlanUnit => ({
  unit_id,
  hex: { row, col },
});

describe('placement', () => {
  test('Baron takes one hex and two team slots', () => {
    expect(index.slots('DA_BaronNashor19')).toBe(2);
    expect(index.slots('DA_Jinx19')).toBe(1);
    const occ = occupancy([at('DA_BaronNashor19', 1, 2)]);
    expect([...occ]).toEqual([[1 * 7 + 2, 0]]);
    expect(fits([], { row: 0, col: 6 })).toBe(true);
    expect(fits([at('DA_Elise19', 0, 4)], { row: 0, col: 4 })).toBe(false);
    expect(fits([at('DA_Elise19', 0, 4)], { row: 0, col: 4 }, [0])).toBe(true);
    expect(fits([], { row: 0, col: 7 })).toBe(false);
  });
});

test("a hex's neighbours are Rust's", () => {
  for (const { hex, neighbours: expected } of neighbourCases)
    expect(neighbours(hex)).toEqual(expected);
});

describe('geometry', () => {
  const g = geometry(60, 4);
  test('odd rows are shifted half a hex right', () => {
    expect(hexOrigin(g, { row: 1, col: 0 }).x).toBe(32);
    expect(hexOrigin(g, { row: 0, col: 0 }).x).toBe(0);
  });

  test('a point finds its hex, and off the board none', () => {
    for (const h of [
      { row: 0, col: 0 },
      { row: 1, col: 3 },
      { row: 3, col: 6 },
    ]) {
      const o = hexOrigin(g, h);
      expect(hexAt(g, o.x + g.w / 2, o.y + g.h / 2)).toEqual(h);
    }
    expect(hexAt(g, -200, -200)).toBeNull();
    expect(hexAt(g, g.width / 2, g.height + 200)).toBeNull();
  });
});

describe('drops', () => {
  const g = geometry(60, 4);
  /** A hex's centre, board pixels. */
  const centre = (row: number, col: number) => {
    const o = hexOrigin(g, { row, col });
    return { x: o.x + g.w / 2, y: o.y + g.h / 2 };
  };
  const hex = (row: number, col: number): Hex => ({ row, col });
  const board = { left: 0, top: 0 };
  const aim = (units: PlanUnit[], pointer: { x: number; y: number }) =>
    aimRosterDrop(units, g, pointer, board, 1);

  test('a roster drop on free hexes places; on units bumps them', () => {
    expect(aim([], centre(2, 3))).toEqual({
      hex: hex(2, 3),
      verdict: 'place',
      bumps: [],
    });
    const units = [at('DA_Lux19', 0, 0), at('DA_Elise19', 2, 3)];
    expect(aim(units, centre(2, 3))).toEqual({
      hex: hex(2, 3),
      verdict: 'bump',
      bumps: [1],
    });
  });

  test('off the board, a roster drop aims nowhere', () => {
    expect(aim([], { x: -200, y: -200 })).toEqual({
      hex: null,
      verdict: 'none',
      bumps: [],
    });
  });

  test('under a CSS zoom, a client point aims where it does unzoomed', () => {
    const zoom = 1.25;
    const offset = { left: 100, top: 50 };
    for (const [row, col] of [
      [0, 0],
      [1, 4],
      [3, 6],
    ]) {
      const c = centre(row, col);
      const client = { x: offset.left + c.x * zoom, y: offset.top + c.y * zoom };
      expect(aimRosterDrop([], g, client, offset, zoom).hex).toEqual(hex(row, col));
    }
  });

  test('a unit moves to a free hex; on its own hex or off the board nothing happens', () => {
    const units = [at('DA_Jinx19', 3, 0)];
    const judge = (to: { x: number; y: number }) => judgeUnit(units, g, 0, to);
    expect(judge(centre(2, 3))).toEqual({ verdict: 'place', target: hex(2, 3) });
    expect(judge(centre(3, 0))).toEqual({ verdict: 'none', target: hex(3, 0) });
    expect(judge({ x: -200, y: -200 })).toEqual({ verdict: 'none', target: null });
  });

  test('onto another unit it swaps, Baron included, even at the edge', () => {
    const units = [at('DA_Jinx19', 0, 0), at('DA_BaronNashor19', 2, 2)];
    const swap = { verdict: 'swap', with: 1 } as const;
    expect(judgeUnit(units, g, 0, centre(2, 2))).toEqual({ ...swap, target: hex(2, 2) });
    const edge = [at('DA_BaronNashor19', 0, 3), at('DA_Elise19', 0, 6)];
    expect(judgeUnit(edge, g, 0, centre(0, 6))).toEqual({ ...swap, target: hex(0, 6) });
  });

  test('a summon moves only to a hex free of units and other summons', () => {
    const units = [at('DA_Jinx19', 3, 0)];
    const summons: PlanSummon[] = [
      { summon_id: 'idol', hex: hex(1, 1) },
      { summon_id: 'flute', hex: hex(1, 5) },
    ];
    const judge = (to: { x: number; y: number }) => judgeSummon(units, summons, g, 0, to);
    expect(judge(centre(3, 0)).verdict).toBe('bad');
    expect(judge(centre(1, 5)).verdict).toBe('bad');
    expect(judge(centre(1, 1))).toEqual({ verdict: 'none', target: hex(1, 1) });
    expect(judge(centre(2, 2))).toEqual({ verdict: 'place', target: hex(2, 2) });
    expect(judge({ x: -200, y: -200 })).toEqual({ verdict: 'none', target: null });
  });
});

test('who joins a board takes the free hex nearest the one they want', () => {
  const units = [at('jinx', 3, 0), at('lux', 3, 1)];
  const summons = [{ summon_id: 'idol', hex: { row: 2, col: 0 } }];
  const joining = [at('annie', 3, 0), at('ekko', 0, 3)];
  const now = withJoining(units, summons, joining);
  expect(now.slice(0, 2)).toEqual(units);
  expect(now.slice(2)).toEqual([at('annie', 2, 1), at('ekko', 0, 3)]);
});
