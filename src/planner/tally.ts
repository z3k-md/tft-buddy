// Trait counts for a plan, as the game shows them (docs/planner.md). Each distinct unit
// counts once however many copies are planned, and each emblem the player holds adds one. K/DA counts
// its champions' stars where Snapshot has read them, and one for any other. Lobby-dependent traits
// (Collab) count only these fixed contributions and are marked.
import type { CatalogIndex } from './catalog';
import type { CatalogTrait, PlanUnit } from './contract/types';

/** Counts its champions' stars, not the champions. */
const STAR_COUNTED = 'DA_KDA19';
/** The player's champions with their best star. */
export type Stars = ReadonlyMap<string, number>;
const NO_STARS: Stars = new Map();

/** What a champion adds to a trait of theirs. */
export function adds(unitId: string, traitId: string, stars: Stars): number {
  return traitId === STAR_COUNTED ? (stars.get(unitId) ?? 1) : 1;
}

export interface TraitTally {
  trait: CatalogTrait;
  /** Distinct units with the trait (their stars for K/DA), plus one per emblem. */
  count: number;
  /** Breakpoints reached: 0 inactive. */
  tier: number;
  /** Riot's style for the tier: 0 inactive, 1 bronze, 2 silver, 3 unique, 4 gold, 5 prismatic. */
  style: number;
  /** The next breakpoint above the count, if any. */
  next: number | null;
  /** Units still needed for the next breakpoint ("+1 →"); null at the top tier. */
  toNext: number | null;
  /** Depends on the lobby (Collab): only fixed contributions are counted. */
  lobby: boolean;
  /** Indices into the plan's units that add to the count, copies of a counted unit included. */
  contributors: number[];
  /** Points contributed by emblems. */
  bonus: number;
}

/**
 * Riot's trait style for a tier (0 inactive, 1 bronze, 2 silver, 3 unique, 4 gold,
 * 5 prismatic), worked out from the breakpoints the way the game's own data falls: one
 * breakpoint is unique, the top is gold (prismatic for five or more tiers, whose second-to-top
 * is gold), the first bronze, the rest silver.
 */
export function styleFor(breakpoints: readonly number[], tier: number): number {
  const n = breakpoints.length;
  if (tier === 0) return 0;
  if (n === 1) return 3;
  if (tier === n) return n >= 5 ? 5 : 4;
  if (n >= 5 && tier === n - 1) return 4;
  return tier === 1 ? 1 : 2;
}

/** A trait style's colour, as a value for `--c`; none for an inactive trait. */
export function styleVar(style: number): string | undefined {
  return style ? `var(--trait-${style})` : undefined;
}

/**
 * How many traits a plan has active, as the game counts them for Jazz and Smeech's unlock:
 * a champion's own (unique) trait doesn't count.
 */
export function activeTraits(tallies: readonly TraitTally[]): number {
  return tallies.filter((t) => t.tier > 0 && !t.trait.unique).length;
}

/** Sort group: active first, then one away from a breakpoint, then the rest. */
function group(t: TraitTally): number {
  if (t.tier > 0) return 0;
  return t.toNext === 1 ? 1 : 2;
}

/**
 * The plan's trait tallies, sorted as the game lists them. `styleOf` gives the game's own style
 * for a count when it is known (the game text's tier styles); the breakpoints decide otherwise.
 */
export function tallyTraits(
  index: CatalogIndex,
  units: readonly PlanUnit[],
  bonus: readonly string[] = [],
  styleOf?: (traitId: string, count: number) => number | null,
  stars = NO_STARS
): TraitTally[] {
  const emblems = new Map<string, number>();
  for (const t of bonus) emblems.set(t, (emblems.get(t) ?? 0) + 1);
  const counts = new Map(emblems);
  const contributors = new Map<string, number[]>();
  // A unit counts once: its copies light up with it, and add nothing.
  const seen = new Set<string>();
  units.forEach(({ unit_id }, i) => {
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
    const tier = trait.breakpoints.filter((b) => count >= b).length;
    const next = trait.breakpoints.find((b) => b > count) ?? null;
    out.push({
      trait,
      count,
      tier,
      style: (tier > 0 ? styleOf?.(id, count) : null) ?? styleFor(trait.breakpoints, tier),
      next,
      toNext: next === null ? null : next - count,
      lobby: trait.lobby_dependent,
      contributors: contributors.get(id) ?? [],
      bonus: emblems.get(id) ?? 0,
    });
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
