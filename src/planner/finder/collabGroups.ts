// The set's Collab groups as the picker lists them.
import type { CollabStatus } from '../../contract';
import { nameKey, type CatalogIndex } from '../catalog';
import { keysOf, wordFit } from '../search/nameFit';

/** Those with a champion that `typed` finds, as in the search; all of them for nothing typed. The ones
 * still possible come first. */
export function groupsWith(index: CatalogIndex, status: CollabStatus, typed: string) {
  const word = nameKey(typed);
  const left = new Set(status.left);
  return status.groups
    .map((units, i) => ({ i, names: units.map((id) => index.nameOf(id)), left: left.has(i) }))
    .filter((g) => g.names.some((name) => wordFit(keysOf(name), word) !== null))
    .sort((a, b) => Number(b.left) - Number(a.left));
}
