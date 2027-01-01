// What Explorer's tests share: the frozen Set 19 set pack, an answer to list, and filters in words.
import stats from '../../../crates/link/tests/fixtures/stats.json';
import type { OverviewPack, Table, TableRow } from '../../contract';
import { CatalogIndex } from '../catalog';
import { set19 } from '../mock/set19';
import { termName } from '../rules/terms';
import { isAnyStar, type Card } from './cards';

export const index = new CatalogIndex(set19);
export const unitId = (name: string) => index.units.find((u) => u.name === name)!.id;
export const itemId = (name: string) => index.catalog.items.find((i) => i.name === name)!.id;
export const [KAYLE, SMEECH, YORICK] = ['Kayle', 'Smeech', 'Yorick'].map(unitId);
export const [RAGEBLADE, EDGE] = ["Guinsoo's Rageblade", 'Infinity Edge'].map(itemId);
export const PENTAKILL = index.traits.find((t) => t.name === 'Pentakill')!.id;

export const pack = { ...stats, items: [], explorer_boards: 'boards' } as unknown as OverviewPack;

const row = (id: string, boards: number, adjusted: number, more: Partial<TableRow> = {}) => ({
  ...{ id, at: null, holder: null, boards, average: adjusted, adjusted, top4: 0.5, win: 0.1 },
  ...more,
});
export const table: Table = {
  overall: 4.5,
  total: { boards: 1000, average: 4.4, adjusted: 4.3, top4: 0.5, win: 0.1 },
  levels: [0, 0, 0, 0].map(() => ({ average: null, boards: 0 })),
  stars: [
    row(KAYLE, 300, 4.5, { at: 1 }),
    row(KAYLE, 1000, 4.3, { at: 2 }),
    row(KAYLE, 300, 3.5, { at: 3 }),
    row(SMEECH, 300, 4.1, { at: 2 }),
    row(YORICK, 9, 2, { at: 2 }),
    row('gone', 500, 1, { at: 2 }),
  ],
  items: [row(RAGEBLADE, 600, 4.2, { holder: KAYLE }), row(itemId('Recurve Bow'), 600, 4)],
  held: [{ unit_id: KAYLE, rows: [row(RAGEBLADE, 500, 4.25)] }],
  holders: [
    { unit_id: KAYLE, boards: 400, share: 0.1, with: 4, without: 4.05 },
    { unit_id: SMEECH, boards: 200, share: 0.2, with: 4.6, without: 4.9 },
  ],
  traits: [
    row(PENTAKILL, 400, 4.2, { at: 3 }),
    row(PENTAKILL, 200, 3.9, { at: 5 }),
    row('gone', 500, 1, { at: 2 }),
  ],
  comps: [row(pack.comps[0].key, 700, 4.2), row('unknown', 700, 4), row('', 100, 5.4)],
};

/** "Kayle 2 +Guinsoo's Rageblade", "not Smeech", "or Yorick 3". What a "not" hides isn't said. */
export const said = (cards: readonly Card[]) =>
  cards.map(({ term: t, items, without, or }) => {
    let name = termName(index, t);
    if (!without) {
      if (t.kind === 'unit' && !isAnyStar(t)) name += ` ${t.star}${t.exact ? '' : '+'}`;
      for (const i of items) name += ` ${i.without ? '-' : '+'}${index.nameOf(i.id)}`;
    }
    return `${or ? 'or ' : ''}${without ? 'not ' : ''}${name}`;
  });
