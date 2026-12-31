// The game's Collab group in the catalog the planner works from (crates/planner/src/collab.rs
// says how Rust settles it). Once the group is known, its champions carry Collab like any trait:
// tallies count them, search finds them, their cards show the icon, and the trait stops being
// marked lobby-dependent. Until then Collab counts only its fixed contributions (Sona, emblems).
import type { Catalog, CollabStatus } from '../contract/types';

/** The game's Collab champions (the group's and the always-Collab ones), or null while no group
 * is known. */
export function collabMembers(status: CollabStatus | null): string[] | null {
  if (!status || status.group === null) return null;
  const group = status.groups[status.group];
  return group ? [...status.always, ...group] : null;
}

/** More champions than this in doubt says nothing yet. */
const MANY = 20;

/** Who has Collab as far as the game has shown it: `sure`, whichever of the groups left it is, and
 * `maybe`, those in the most of them first. Null while that's still anyone. */
export function collabFaces(status: CollabStatus): { sure: string[]; maybe: string[] } | null {
  const known = collabMembers(status);
  if (known) return { sure: known, maybe: [] };
  const count = new Map<string, number>();
  for (const g of status.left)
    for (const id of status.groups[g]) count.set(id, (count.get(id) ?? 0) + 1);
  const ids = [...count.keys()].sort((a, b) => count.get(b)! - count.get(a)!);
  const maybe = ids.filter((id) => count.get(id)! < status.left.length);
  if (maybe.length > MANY) return null;
  return {
    sure: [...status.always, ...ids.filter((id) => count.get(id) === status.left.length)],
    maybe,
  };
}

/** The catalog with the game's Collab group carrying the trait; unchanged while none is known. */
export function withCollab(catalog: Catalog, status: CollabStatus | null): Catalog {
  const members = collabMembers(status);
  if (!status || !members) return catalog;
  const has = new Set(members);
  const id = status.trait_id;
  return {
    ...catalog,
    units: catalog.units.map((u) =>
      has.has(u.id) && !u.traits.includes(id) ? { ...u, traits: [...u.traits, id] } : u
    ),
    traits: catalog.traits.map((t) => (t.id === id ? { ...t, lobby_dependent: false } : t)),
  };
}
