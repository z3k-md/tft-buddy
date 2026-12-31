// Auto-placement as crates/planner does it, for the mock bridge (mock.ts) to stand in for Rust:
// where a new unit goes, units without a hex, and the summons a plan calls for.
import { fits, hexKey, neighbours, occupancy, onBoard } from '../board/board';
import type { CatalogIndex } from '../catalog';
import { tallyTraits } from '../tally';
import type { CatalogUnit, Hex, PlanSummon, PlanUnit } from '../contract/types';
import { BACK_FILL, BOARD_COLS, FRONT_FILL } from '../contract/types';

/** Front-liners, as crates/planner `CatalogUnit::front_liner`: tanks; fighters and assassins
 * unless their range is known to be 4 or more; specialists and unknown roles at range 1. */
function isFrontLiner(unit: CatalogUnit): boolean {
  switch (unit.role) {
    case 'tank':
      return true;
    case 'fighter':
    case 'assassin':
      return unit.range === null || unit.range < 4;
    case 'specialist':
    case 'unknown':
      return unit.range !== null && unit.range <= 1;
    default:
      return false;
  }
}

/** The hexes in auto-placement's order for a front-liner or anyone else. */
function fillOrder(front: boolean): Hex[] {
  const rows = front ? [0, 1, 2, 3] : [3, 2, 1, 0];
  const cols = front ? FRONT_FILL : BACK_FILL;
  return rows.flatMap((row) => cols.map((col) => ({ row, col })));
}

/**
 * Where auto-placement puts a new unit (crates/planner `PlanEdit::Add`): front-liners on rows 0,
 * 1, then 2, 3 in FRONT_FILL order, the rest on rows 3, 2, then 1, 0 in BACK_FILL order, at the
 * first hex that fits (a full side spills into the other); null only on a full board. It steps
 * around summons unless nothing else fits.
 */
export function autoHex(
  units: readonly PlanUnit[],
  unit: CatalogUnit,
  summons: readonly PlanSummon[] = []
): Hex | null {
  const order = fillOrder(isFrontLiner(unit)).filter((h) => fits(units, h));
  const held = new Set(summons.flatMap((s) => (s.hex ? [hexKey(s.hex)] : [])));
  return order.find((h) => !held.has(hexKey(h))) ?? order[0] ?? null;
}

/** How many the front row has before every melee unit who is no tank stands behind it, and before
 * the best of them does. */
const FRONT_LINE = 5;
const LEAST_FRONT = 3;

type Line = 'tank' | 'melee' | 'reach' | 'back';

/** Which line of a team a unit stands in: tanks, melee, those with some reach, ranged. */
function lineOf(unit: CatalogUnit): Line {
  if (unit.role === 'tank') return 'tank';
  if (unit.range === null)
    return unit.role === 'fighter' || unit.role === 'assassin' ? 'melee' : 'back';
  return unit.range >= 4 ? 'back' : unit.range > 1 ? 'reach' : 'melee';
}

/** Where a whole team stands (crates/planner `arrange`): the main tanks at the ends of the front row
 * with the others between them, the best melee carry behind it on a flank, and the ranged along the
 * back row from the corners in. `holders` are the units with a full build; without any, cost alone
 * says who matters most. */
export function arrange(
  index: CatalogIndex,
  unitIds: readonly string[],
  bonus: readonly string[] = [],
  holders: readonly string[] = []
): (Hex | null)[] {
  const known = unitIds.flatMap((id, at) => {
    const unit = index.unit(id);
    return unit ? [{ at, cost: unit.cost, line: lineOf(unit), bare: +!holders.includes(id) }] : [];
  });
  const of = (line: Line) =>
    known
      .filter((u) => u.line === line)
      .sort((a, b) => a.bare - b.bare || b.cost - a.cost)
      .map((u) => u.at);
  const front = of('tank');
  const melee = of('melee');
  const units = unitIds.map((unit_id) => ({ unit_id, hex: null }));
  const counts = new Map(tallyTraits(index, units, bonus).map((t) => [t.trait.id, t.count]));
  const summon = +index.catalog.summons.some(
    (s) => !s.empowers_adjacent && (counts.get(s.trait_id) ?? 0) >= s.count
  );

  const tanks = front.length;
  while (melee.length && front.length + summon < (melee.length > 1 ? FRONT_LINE : LEAST_FRONT))
    front.push(melee.pop()!);
  const second = [...front.splice(BOARD_COLS - summon), ...melee, ...of('reach')];
  // The second of the main tanks goes to the far end.
  if (tanks > 1) front.push(...front.splice(1, 1));

  // An even row leaves the middle free, as does one that a summon joins.
  const open = summon || front.length % 2 === 0 ? 1 : 0;
  const frontCols = FRONT_FILL.slice(open, open + front.length).sort((a, b) => a - b);
  // The hexes just outside its ends, then the rest.
  const flanks = frontCols.length ? [frontCols.at(-1)!, frontCols[0] - 1] : [];
  const secondCols = [...flanks.filter((col) => col >= 0), ...FRONT_FILL];
  const back = known.filter((u) => u.line === 'back').sort((a, b) => a.bare - b.bare);

  const taken = new Set<number>();
  const hexes: (Hex | null)[] = unitIds.map(() => null);
  const stand = (team: readonly number[], row: number, cols: readonly number[]) => {
    const own = cols.map((col) => ({ row, col }));
    for (const at of team) {
      const hex = [...own, ...fillOrder(row < 2)].find((h) => !taken.has(hexKey(h)));
      if (!hex) return;
      hexes[at] = hex;
      taken.add(hexKey(hex));
    }
  };
  stand(front, 0, frontCols);
  stand(second, 1, secondCols);
  stand(
    back.map((u) => u.at),
    3,
    BACK_FILL
  );
  return hexes;
}

/**
 * Places every unit without a hex where auto-placement puts it, in plan order
 * (crates/planner `place_unplaced`): one stays off the board only while the board is full.
 */
export function placeUnplaced(
  index: CatalogIndex,
  units: readonly PlanUnit[],
  summons: readonly PlanSummon[]
): PlanUnit[] {
  const out = units.map((u) => ({ ...u }));
  for (const u of out) {
    const unit = index.unit(u.unit_id);
    if (!u.hex && unit) u.hex = autoHex(out, unit, summons);
  }
  return out;
}

/**
 * Where a summon that empowers its neighbours lands (crates/planner `beside_trait`): the free hex
 * next to the most units with `traitId`, then the most units of any kind, then first in
 * front-liner order; null when no free hex is next to a unit with the trait.
 */
function besideTrait(
  index: CatalogIndex,
  units: readonly PlanUnit[],
  taken: ReadonlySet<number>,
  traitId: string
): Hex | null {
  const at = occupancy(units);
  let best: Hex | null = null;
  let bestScore = [0, 0];
  for (const hex of fillOrder(true)) {
    if (taken.has(hexKey(hex))) continue;
    const near = new Set(neighbours(hex).flatMap((n) => at.get(hexKey(n)) ?? []));
    const own = [...near].filter((i) => index.unit(units[i].unit_id)?.traits.includes(traitId));
    const score = [own.length, near.size];
    const better =
      score[0] > bestScore[0] || (score[0] === bestScore[0] && score[1] > bestScore[1]);
    if (score[0] > 0 && better) {
      best = hex;
      bestScore = score;
    }
  }
  return best;
}

/**
 * The summons the units (and +1 traits) call for (crates/planner `sync_summons`): each catalog
 * summon whose trait count is reached, keeping its hex while that is on the board and free. One
 * without a free hex goes beside its trait's units when it empowers its neighbours, else on the
 * first free hex in front-liner order.
 */
export function syncSummons(
  index: CatalogIndex,
  units: readonly PlanUnit[],
  summons: readonly PlanSummon[],
  bonus: readonly string[] = []
): PlanSummon[] {
  const counts = new Map(tallyTraits(index, units, bonus).map((t) => [t.trait.id, t.count]));
  const next: PlanSummon[] = index.catalog.summons
    .filter((s) => (counts.get(s.trait_id) ?? 0) >= s.count)
    .map((s) => ({ summon_id: s.id, hex: summons.find((p) => p.summon_id === s.id)?.hex ?? null }));
  const taken = new Set(occupancy(units).keys());
  for (const s of next) {
    if (s.hex && onBoard(s.hex) && !taken.has(hexKey(s.hex))) taken.add(hexKey(s.hex));
    else s.hex = null;
  }
  for (const s of next) {
    if (s.hex) continue;
    const cs = index.summon(s.summon_id);
    s.hex =
      (cs?.empowers_adjacent ? besideTrait(index, units, taken, cs.trait_id) : null) ??
      fillOrder(true).find((h) => !taken.has(hexKey(h))) ??
      null;
    if (s.hex) taken.add(hexKey(s.hex));
  }
  return next;
}
