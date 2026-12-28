// The roster in its groups (ResultList.vue): by cost, by origin, class or trait, or A–Z.
import { computed, ref } from 'vue';
import { byCostThenName, type CatalogIndex } from './catalog';
import type { TraitTally } from './tally';
import type { CatalogTrait, CatalogUnit, RosterGroup } from './types';

export interface Section {
  key: string;
  label: string;
  /** A cost section: its header is a coin and the cost, as the game's planner shows it. */
  cost?: number;
  trait?: CatalogTrait;
  have?: number;
  units: CatalogUnit[];
}

type Tallies = ReadonlyMap<string, TraitTally>;

const byName = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name);

const GROUP_KEY = 'buddy.planner.group';
const GROUPS: readonly RosterGroup[] = ['cost', 'origin', 'class', 'trait', 'name'];

/** The grouping to show for the one chosen: Trait stands for Origin when the catalog tells origins
 * from classes, and Origin or Class for Trait when it doesn't. */
export function groupFor(chosen: RosterGroup, hasKinds: boolean): RosterGroup {
  if (hasKinds) return chosen === 'trait' ? 'origin' : chosen;
  return chosen === 'origin' || chosen === 'class' ? 'trait' : chosen;
}

/** The grouping the player chose last, kept for the next time. */
export function useRosterGroup(index: () => CatalogIndex) {
  const saved = localStorage.getItem(GROUP_KEY);
  const chosen = ref(GROUPS.find((g) => g === saved) ?? 'cost');
  return computed<RosterGroup>({
    get: () => groupFor(chosen.value, index().hasKinds),
    set(group) {
      chosen.value = group;
      localStorage.setItem(GROUP_KEY, group);
    },
  });
}

/** Trait group order: the plan's traits first (most units first), then the rest by name. */
export function traitOrder(index: CatalogIndex, byTrait: Tallies): string[] {
  const have = (t: CatalogTrait) => byTrait.get(t.id)?.count ?? 0;
  return [...index.traits].sort((a, b) => have(b) - have(a) || byName(a, b)).map((t) => t.id);
}

/** `units` in their groups; trait groups come in `order` (see traitOrder). */
export function rosterSections(
  index: CatalogIndex,
  units: readonly CatalogUnit[],
  group: RosterGroup,
  byTrait: Tallies,
  order: readonly string[]
): Section[] {
  if (group === 'name') return [{ key: 'all', label: '', units: [...units].sort(byName) }];
  if (group === 'cost') {
    const costs = [...new Set(units.map((u) => u.cost))].sort((a, b) => a - b);
    return costs.map((cost) => ({
      key: String(cost),
      label: `${cost} cost`,
      cost,
      units: units.filter((u) => u.cost === cost).sort(byName),
    }));
  }
  // Single-unit traits would be a section per unit: they're left out.
  const rank = new Map(order.map((id, i) => [id, i]));
  const shared: Section[] = index
    .shared(group === 'trait' ? null : group)
    .map((t) => ({
      key: t.id,
      label: t.name,
      trait: t,
      have: byTrait.get(t.id)?.count ?? 0,
      units: units.filter((u) => u.traits.includes(t.id)).sort(byCostThenName),
    }))
    .filter((s) => s.units.length)
    .sort((a, b) => (rank.get(a.key) ?? 1e9) - (rank.get(b.key) ?? 1e9));
  // Units with only single-unit traits would otherwise be missing: they close the list.
  const grouped = new Set(shared.flatMap((s) => s.units.map((u) => u.id)));
  const rest = units.filter((u) => !grouped.has(u.id)).sort(byCostThenName);
  return rest.length ? [...shared, { key: 'other', label: 'Other', units: rest }] : shared;
}

/** The breakpoint `have` units reach in a trait (breakpoints ascend): its index, or -1. */
export function reached(t: CatalogTrait, have: number): number {
  return t.breakpoints.filter((b) => have >= b).length - 1;
}

/** Base names two units share (the Akalis): their tiles show the full name. */
export function sharedNames(units: readonly CatalogUnit[]): Set<string> {
  const names = units.map((u) => u.base_name);
  return new Set(names.filter((n, i) => names.indexOf(n) !== i));
}
