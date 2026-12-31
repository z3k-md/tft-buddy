// What the roster shows (RosterGrid.vue): the champions by cost, and which go by their full name.
import type { CatalogUnit } from '../contract/types';

/** A cost and its champions, by name. */
export interface Tier {
  cost: number;
  units: CatalogUnit[];
}

/** `units` by cost, cheapest first. */
export function costTiers(units: readonly CatalogUnit[]): Tier[] {
  const costs = [...new Set(units.map((u) => u.cost))].sort((a, b) => a - b);
  return costs.map((cost) => ({
    cost,
    units: units.filter((u) => u.cost === cost).sort((a, b) => a.name.localeCompare(b.name)),
  }));
}

/** Base names two units share (the Akalis): their tiles show the full name. */
export function sharedNames(units: readonly CatalogUnit[]): Set<string> {
  const names = units.map((u) => u.base_name);
  return new Set(names.filter((n, i) => names.indexOf(n) !== i));
}
