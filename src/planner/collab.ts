// The game's Collab group in the catalog the planner works from (crates/planner/src/collab.rs
// says how Rust settles it). Once the group is known, its champions carry Collab like any trait:
// tallies count them, search finds them, their cards show the icon, and the trait stops being
// marked lobby-dependent. Until then Collab counts only its fixed contributions (Sona, emblems).
import type { Catalog, CollabStatus } from './types';

/** The game's Collab champions (the group's and the always-Collab ones), or null while no group
 * is known. */
export function collabMembers(status: CollabStatus | null): string[] | null {
  if (!status || status.group === null) return null;
  const group = status.groups[status.group];
  return group ? [...status.always, ...group] : null;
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
