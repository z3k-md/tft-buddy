// The item strip's small rules: the order its items sit in, and what a click on one holds.
import type { CatalogItem } from './types';

/** The components in the order the game lists them: attack, magic, defence, then the rest. */
const COMPONENTS = [
  'BFSword',
  'RecurveBow',
  'NeedlesslyLargeRod',
  'TearOfTheGoddess',
  'ChainVest',
  'NegatronCloak',
  'GiantsBelt',
  'SparringGloves',
  'Spatula',
  'FryingPan',
];
/** How many items a champion holds. */
const MAX_HELD = 3;

function componentRank(id: string): number {
  const at = COMPONENTS.findIndex((c) => id.endsWith(c));
  return at < 0 ? COMPONENTS.length : at;
}

/** Crafted items by their components, all the sword ones first, then the bow ones, and so on. */
export function byComponents(items: readonly CatalogItem[]): CatalogItem[] {
  const key = (i: CatalogItem) => {
    const [a, b] = (i.components ?? ['', '']).map(componentRank).sort((x, y) => x - y);
    return a * 100 + b;
  };
  return [...items].sort((a, b) => key(a) - key(b) || a.name.localeCompare(b.name));
}

/** The components themselves, in that order. */
export function inComponentOrder(items: readonly CatalogItem[]): CatalogItem[] {
  return items
    .filter((i) => i.kind === 'component')
    .sort((a, b) => componentRank(a.id) - componentRank(b.id) || a.name.localeCompare(b.name));
}

/** It takes all three slots. */
const THIEFS_GLOVES = 'DA_ThiefsGloves';

/** Holds one more item, a repeat included; with no slot left it takes the last one's place. */
export function holdItem(held: readonly string[], id: string): string[] {
  if (id === THIEFS_GLOVES || held.includes(THIEFS_GLOVES)) return [id];
  return [...held.slice(0, MAX_HELD - 1), id];
}

/** "2nd", "3rd": which copy of an item this is. */
export const ordinal = (n: number) => (n === 2 ? '2nd' : n === 3 ? '3rd' : `${n}th`);
