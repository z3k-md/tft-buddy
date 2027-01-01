// The items to pick from for one of Explorer's champions.
import type { Table } from '../../contract';
import type { CatalogIndex } from '../catalog';

/** The kinds an item can be picked from, in order. */
const PICKED = ['completed', 'emblem', 'artifact', 'radiant'] as const;

/** Every item by its kind, those a champion holds most first. */
export function itemsFor(index: CatalogIndex, table: Table | null, unitId: string) {
  const rows = table?.held.find((h) => h.unit_id === unitId)?.rows ?? table?.items ?? [];
  const boards = new Map(rows.map((r) => [r.id, r.boards]));
  const by = (id: string) => boards.get(id) ?? 0;
  const items = [...index.catalog.items].sort((a, b) => by(b.id) - by(a.id));
  return PICKED.map((kind) => ({
    kind,
    ids: items.filter((i) => i.kind === kind).map((i) => i.id),
  })).filter((s) => s.ids.length);
}
