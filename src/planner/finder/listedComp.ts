// A ranked comp as a list shows it, whether the stats pack has it or a search's answer, and the
// board it opens as.
import { byCarries, pickLineup } from '../comps';
import type { CatalogIndex } from '../catalog';
import type { CompBoard } from '../plans';
import { THIN_COPIES, type CompRow, type StatsComp, type Term } from '../../contract';
import { itemsOf } from '../rules/terms';

export interface ListedComp {
  /** Its own in the list: a comp can be there at two depths of its trait, and again without a term. */
  id: string;
  key: string;
  name: string;
  /** On too few of the sample's boards to say much: dimmed, after the rest. */
  thin: boolean;
  avg_place: number;
  count: number;
  /** Null for comps found by a search. */
  top4_rate: number | null;
  win_rate: number | null;
  /** Everyone on its board, whoever holds items first. */
  unit_ids: string[];
  /** Who holds what, where that's known already. */
  items: ReadonlyMap<string, readonly string[]>;
}

/** A comp of the pack on its most played late board; null for one with no board. */
export function fromPack(index: CatalogIndex, comp: StatsComp): ListedComp | null {
  const lineup = pickLineup(comp);
  if (!lineup) return null;
  const { key, name, avg_place, top4_rate, win_rate, count, carries } = comp;
  return {
    id: key,
    key,
    name,
    thin: count < THIN_COPIES,
    avg_place,
    top4_rate,
    win_rate,
    count,
    unit_ids: byCarries(index, lineup.unit_ids, carries),
    items: new Map(),
  };
}

/** A comp of an answer's games, all of them or those `without` some of the terms. */
export function fromAnswer(row: CompRow, without: readonly number[]): ListedComp {
  return {
    id: [row.key, row.depth?.count, without].join(' '),
    key: row.key,
    name: row.name,
    thin: false,
    avg_place: row.average,
    count: row.boards,
    top4_rate: null,
    win_rate: null,
    unit_ids: [...row.carriers.map((c) => c.unit_id), ...row.unit_ids],
    items: new Map(row.carriers.map((c) => [c.unit_id, c.item_ids])),
  };
}

/** A comp's board, with the emblems searched for that it holds. */
export function boardOf(
  index: CatalogIndex,
  comp: ListedComp,
  question: readonly Term[]
): CompBoard {
  const searched = new Set(itemsOf(question));
  const held = [...comp.items.values()].flat().filter((id) => searched.has(id));
  const bonus_traits = held.flatMap((id) => index.item(id)?.grants_trait ?? []);
  return { unit_ids: [...comp.unit_ids], bonus_traits };
}
