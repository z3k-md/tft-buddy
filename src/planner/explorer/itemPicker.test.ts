// `bun test`. What a champion in Explorer can be given, over the frozen Set 19 set pack.
import { expect, test } from 'bun:test';
import type { Table } from '../../contract';
import { itemsFor } from './itemPicker';
import { EDGE, index, KAYLE, RAGEBLADE } from './testing';

test('those to pick from are by kind, what the champion holds most first', () => {
  const rows = [EDGE, RAGEBLADE].map((id, i) => ({ id, boards: 10 + i }));
  const table = { held: [{ unit_id: KAYLE, rows }], items: [] } as unknown as Table;
  const [crafted] = itemsFor(index, table, KAYLE);
  expect([crafted.kind, ...crafted.ids.slice(0, 2)]).toEqual(['completed', RAGEBLADE, EDGE]);
  expect(itemsFor(index, null, KAYLE)[0].ids).toHaveLength(crafted.ids.length);
});
