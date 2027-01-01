// What Explorer lists: everything on the boards its filters leave, a row each, in one of four tabs.
import type { HolderRow, OverviewPack, Table, TableRow, Term } from '../../contract';
import { ITEM_HEADINGS, type CatalogIndex } from '../catalog';
import { termName } from '../terms';
import { less } from '../../ui/numbers';
import { anyStar, isAboutHolders, termsAlone, unitsAlone, type Card } from './cards';

export const EXPLORER_TABS = ['champions', 'items', 'traits', 'comps'] as const;
export type ExplorerTab = (typeof EXPLORER_TABS)[number];
/** What the items listed can be; the rest are under all of them. */
export type ListedKind = keyof typeof ITEM_HEADINGS | 'all';
export const ITEM_LABELS: Record<ListedKind, string> = {
  all: 'All',
  ...ITEM_HEADINGS,
};
/** With more champions whose items can be listed than this, they're a list by name. */
export const HOLDER_FACES = 5;
/** What Adjusted is, on hover. */
export const ADJUSTED =
  'Against boards of the same comp, final level and number of items · Few games count for less';

export interface TableView {
  tab: ExplorerTab;
  /** Champions star by star. */
  split: boolean;
  /** Whose items; null for anyone's. */
  on: string | null;
  kind: ListedKind;
}

interface Row {
  key: string;
  id: string;
  name: string;
  boards: number;
  /** The share of the games, or of a champion's builds when it's listed for what it holds. */
  play: number;
  adjusted: number | null;
  /** `adjusted` against that of all the games, or against `averageWithout`. */
  delta: number | null;
}
interface PlacedRow extends Row {
  average: number | null;
  top4: number;
  win: number;
}
/** A champion, an item or a trait on the boards. */
interface TermRow extends PlacedRow {
  kind: 'term';
  /** What filtering by it adds. */
  term: Term;
  /** What leaving it out leaves out: a champion at any star, so null where they're by star. */
  out: Term | null;
  /** Who holds an item most. */
  holder: string | null;
}
/** A comp by its key; an empty one for the boards of none. */
interface CompRow extends PlacedRow {
  kind: 'comp';
}
/** A champion by what the items asked for do for it. */
interface HoldingRow extends Row {
  kind: 'holder';
  averageWithout: number;
}
/** One line of the table. */
export type ExplorerRow = TermRow | CompRow | HoldingRow;

/** Everything in one tab, but what every game has because a filter says so. */
export function rowsOf(
  index: CatalogIndex,
  pack: OverviewPack | null,
  cards: readonly Card[],
  table: Table,
  { tab, split, on, kind }: TableView
): ExplorerRow[] {
  const everywhere = termsAlone(cards);
  const placed = (of: TableRow, name: string): PlacedRow => ({
    key: `${of.id} ${of.at ?? ''}`,
    id: of.id,
    name,
    boards: of.boards,
    play: of.boards / table.total.boards,
    average: of.average,
    top4: of.top4,
    win: of.win,
    adjusted: of.adjusted,
    delta: less(of.adjusted, table.total.adjusted),
  });
  const row = (of: TableRow, term: Term, out: Term | null = term): TermRow => ({
    kind: 'term',
    ...placed(of, termName(index, term)),
    term,
    out,
    holder: of.holder,
  });
  switch (tab) {
    case 'champions': {
      if (isAboutHolders(cards)) return table.holders.flatMap((h) => holderRow(index, h) ?? []);
      const there = unitsAlone(cards);
      return table.stars.flatMap((r) => {
        const star = r.at ?? 0;
        if (!index.unit(r.id) || (!split && (star !== 2 || there.includes(r.id)))) return [];
        const term: Term = { kind: 'unit', id: r.id, star, exact: true };
        return [row(r, term, split ? null : anyStar(r.id))];
      });
    }
    case 'items': {
      const rows = on ? table.held.find((h) => h.unit_id === on)?.rows : table.items;
      return (rows ?? []).flatMap((r) => {
        const item = index.item(r.id);
        if (!item || item.kind === 'component' || (kind !== 'all' && item.kind !== kind)) return [];
        if (everywhere.some((t) => t.kind === 'item' && t.id === r.id && t.on === on)) return [];
        return [row(r, { kind: 'item', id: r.id, on })];
      });
    }
    case 'traits':
      return table.traits.flatMap((r) => {
        if (!index.trait(r.id)) return [];
        if (everywhere.some((t) => t.kind === 'trait' && t.id === r.id)) return [];
        return [row(r, { kind: 'trait', id: r.id, count: r.at ?? 0 })];
      });
    case 'comps':
      return table.comps.flatMap((r) => {
        const name = r.id ? pack?.comps.find((c) => c.key === r.id)?.name : 'Other';
        return name ? [{ kind: 'comp', ...placed(r, name) }] : [];
      });
  }
}

function holderRow(index: CatalogIndex, of: HolderRow): HoldingRow | null {
  const id = of.unit_id;
  if (!index.unit(id)) return null;
  return {
    kind: 'holder',
    key: id,
    id,
    name: index.nameOf(id),
    boards: of.boards,
    play: of.share,
    adjusted: of.with,
    averageWithout: of.without,
    delta: less(of.with, of.without),
  };
}

/** Of a row's numbers. */
export type NumberColumn =
  'boards' | 'play' | 'average' | 'top4' | 'win' | 'adjusted' | 'averageWithout' | 'delta';
export type Column = 'name' | NumberColumn;
export interface Sort {
  by: Column;
  /** The smallest first. */
  up: boolean;
}
/** Those whose best is their smallest. */
const UP: readonly Column[] = ['name', 'average', 'adjusted', 'averageWithout', 'delta'];

/** A heading clicked: its best first, and the other way round when it's sorted by already. */
export const sortedBy = (last: Sort, by: Column): Sort => ({
  by,
  up: last.by === by ? !last.up : UP.includes(by),
});

/** A row's number in a column; null when it has none there. */
export const numberIn = (row: ExplorerRow, by: NumberColumn): number | null =>
  (row as Partial<Record<NumberColumn, number | null>>)[by] ?? null;

/** By one column; what has no number there goes last. */
export function sortRows(rows: readonly ExplorerRow[], { by, up }: Sort): ExplorerRow[] {
  const sign = up ? 1 : -1;
  return rows.toSorted((a, b) => {
    const more = b.boards - a.boards;
    if (by === 'name') return sign * a.name.localeCompare(b.name) || more;
    const [x, y] = [numberIn(a, by), numberIn(b, by)];
    if (x === null || y === null) return Number(x === null) - Number(y === null);
    return sign * (x - y) || more;
  });
}

/** The fewest games to be listed, to choose from. */
export const FEWEST = [10, 30, 100, 300, 1000, 3000] as const;
/** The fewest builds with an item to list a champion for it, however rare it is. */
export const FEWEST_HELD = 30;
/** The one for so many games: enough of them that luck doesn't fill the top. */
export function fewestFor(games: number): number {
  const enough = Math.min(100, games * 0.005);
  return FEWEST.findLast((n) => n <= enough) ?? FEWEST[0];
}
