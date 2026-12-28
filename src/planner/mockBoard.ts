// Auto-placement as crates/planner does it, for the mock bridge (mock.ts) to stand in for Rust:
// where a new unit goes, units without a hex, and the summons a plan calls for.
import { fits, hexKey, neighbours, occupancy, onBoard } from './board';
import type { CatalogIndex } from './catalog';
import { tallyTraits } from './tally';
import type { CatalogUnit, Hex, PlanSummon, PlanUnit } from './types';
import { BACK_FILL, FRONT_FILL } from './types';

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

/** How many the front row takes before melee units who are no tank stand behind it. */
const FRONT_LINE = 5;

/** Which line of a team a unit stands in: tanks, melee, those with some reach, ranged. */
function lineOf(unit: CatalogUnit): number {
  if (unit.role === 'tank') return 0;
  if (unit.range === null) return unit.role === 'fighter' || unit.role === 'assassin' ? 1 : 3;
  return unit.range >= 4 ? 3 : unit.range > 1 ? 2 : 1;
}

/** Where a whole team stands (crates/planner `arrange`): tanks in the middle of the front row,
 * melee on their flanks, those with some reach behind them, and the ranged along the back row from
 * the corners in. */
export function arrange(index: CatalogIndex, unitIds: readonly string[]): (Hex | null)[] {
  const team = unitIds
    .flatMap((id, at) => {
      const unit = index.unit(id);
      return unit ? [{ at, line: lineOf(unit) }] : [];
    })
    .sort((a, b) => a.line - b.line);
  const taken = new Set<number>();
  const hexes: (Hex | null)[] = unitIds.map(() => null);
  team.forEach(({ at, line }, nth) => {
    const row = line === 3 ? 3 : line === 0 || (line === 1 && nth < FRONT_LINE) ? 0 : 1;
    const own = (row === 3 ? BACK_FILL : FRONT_FILL).map((col) => ({ row, col }));
    const hex = [...own, ...fillOrder(row < 2)].find((h) => !taken.has(hexKey(h)));
    if (!hex) return;
    hexes[at] = hex;
    taken.add(hexKey(hex));
  });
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
