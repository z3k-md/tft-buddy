// The Items tab's small rules: the order its items sit in, and what a click on one holds.
import type { CatalogItem } from '../contract/types';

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

/** They take all three slots. */
const THIEFS_GLOVES = ['DA_ThiefsGloves', 'DA_ThiefsGlovesRadiant'];

/** What a radiant is made of: their ids differ by the word. Any other item is itself. */
export const plainOf = (id: string) => id.replace(/_?Radiant$/, '');

/** Holds one more item, a repeat included. A radiant takes the place of the item it's made of, and
 * with no slot left one takes the last one's. */
export function holdItem(held: readonly string[], id: string): string[] {
  if ([id, ...held].some((i) => THIEFS_GLOVES.includes(i))) return [id];
  const made = plainOf(id) === id ? -1 : held.indexOf(plainOf(id));
  if (made >= 0) return held.with(made, id);
  return [...held.slice(0, MAX_HELD - 1), id];
}

/** Radiants where the items they're made of are among `crafted`, any others after them. */
export function byPlain(
  radiants: readonly CatalogItem[],
  crafted: readonly CatalogItem[]
): CatalogItem[] {
  const at = new Map(crafted.map((i, n) => [i.id, n]));
  const key = (i: CatalogItem) => at.get(plainOf(i.id)) ?? crafted.length;
  return [...radiants].sort((a, b) => key(a) - key(b) || a.name.localeCompare(b.name));
}
