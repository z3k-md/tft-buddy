// Trait counts for a plan, as the game shows them (docs/planner.md). Each distinct unit
// counts once however many copies are planned, and each emblem the player holds adds one. K/DA counts
// its champions' stars where Snapshot has read them, and one for any other. Lobby-dependent traits
// (Collab) count only these fixed contributions and are marked.
import type { CatalogIndex } from '../catalog';
import { STAR_COUNTED, type CatalogTrait, type PlanUnit } from '../../contract';

/** The player's champions with their best star. */
export type Stars = ReadonlyMap<string, number>;
const NO_STARS: Stars = new Map();
const NO_ONE: ReadonlySet<number> = new Set();

/** What a champion adds to a trait of theirs: K/DA counts its champions' stars. */
export function adds(unitId: string, traitId: string, stars: Stars): number {
  return traitId === STAR_COUNTED ? (stars.get(unitId) ?? 1) : 1;
}

export interface TraitTally {
  trait: CatalogTrait;
  /** Distinct units with the trait (their stars for K/DA), plus one per emblem. */
  count: number;
  /** Breakpoints reached: 0 inactive. */
  tier: number;
  /** `CatalogIndex.styleOf`. */
  style: number;
  /** The next breakpoint above the count, if any. */
  next: number | null;
  /** Units still needed for the next breakpoint ("+1 →"); null at the top tier. */
  toNext: number | null;
  /** Depends on the lobby (Collab): only fixed contributions are counted. */
  lobby: boolean;
  /** Indices into the units that add to the count, copies of a counted unit included. */
  contributors: number[];
  /** Points contributed by emblems. */
  bonus: number;
}

/**
 * How many traits a plan has active, as the game counts them for Jazz and Smeech's unlock:
 * a champion's own (unique) trait doesn't count.
 */
export function activeTraits(tallies: readonly TraitTally[]): number {
  return tallies.filter((t) => t.tier > 0 && t.trait.kind !== 'unique').length;
}

/** Sort group: active first, then one away from a breakpoint, then the rest. */
function group(t: TraitTally): number {
  if (t.tier > 0) return 0;
  return t.toNext === 1 ? 1 : 2;
}

/** A trait at `count`, with the units and the emblems that add to it. */
export function tallyAt(
  index: CatalogIndex,
  trait: CatalogTrait,
  count: number,
  contributors: number[] = [],
  bonus = 0
): TraitTally {
  const next = trait.breakpoints.find((b) => b > count) ?? null;
  return {
    trait,
    count,
    tier: trait.breakpoints.filter((b) => count >= b).length,
    style: index.styleOf(trait.id, count),
    next,
    toNext: next === null ? null : next - count,
    lobby: trait.lobby_dependent,
    contributors,
    bonus,
  };
}

/** The trait tallies of `units` less those at `sits`, sorted as the game lists them. */
export function tallyTraits(
  index: CatalogIndex,
  units: readonly PlanUnit[],
  bonus: readonly string[] = [],
  stars = NO_STARS,
  sits = NO_ONE
): TraitTally[] {
  const emblems = new Map<string, number>();
  for (const t of bonus) emblems.set(t, (emblems.get(t) ?? 0) + 1);
  const counts = new Map(emblems);
  const contributors = new Map<string, number[]>();
  // A unit counts once: its copies light up with it, and add nothing.
  const seen = new Set<string>();
  units.forEach(({ unit_id }, i) => {
    if (sits.has(i)) return;
    const copy = seen.has(unit_id);
    seen.add(unit_id);
    for (const t of new Set(index.unit(unit_id)?.traits)) {
      if (!copy) counts.set(t, (counts.get(t) ?? 0) + adds(unit_id, t, stars));
      contributors.set(t, [...(contributors.get(t) ?? []), i]);
    }
  });

  const out: TraitTally[] = [];
  for (const [id, count] of counts) {
    const trait = index.trait(id);
    if (!trait || count <= 0) continue;
    out.push(tallyAt(index, trait, count, contributors.get(id), emblems.get(id)));
  }
  return out.sort(
    (a, b) =>
      group(a) - group(b) ||
      b.style - a.style ||
      b.tier - a.tier ||
      b.count - a.count ||
      a.trait.name.localeCompare(b.trait.name)
  );
}

/** The traits one more champion takes to a breakpoint, and which. */
export function nextSteps(tallies: readonly TraitTally[]): Map<string, number> {
  const near = tallies.filter((t) => t.count > 0 && t.toNext === 1);
  return new Map(near.map((t) => [t.trait.id, t.next!]));
}
