// Explorer's filters in words, for its tests.
import type { CatalogIndex } from '../catalog';
import { termName } from '../terms';
import { isAnyStar, type Card } from './cards';

/** "Kayle 2 +Guinsoo's Rageblade", "not Smeech", "or Yorick 3". What a "not" hides isn't said. */
export const saying = (index: CatalogIndex) => (cards: readonly Card[]) =>
  cards.map(({ term: t, items, without, or }) => {
    let name = termName(index, t);
    if (!without) {
      if (t.kind === 'unit' && !isAnyStar(t)) name += ` ${t.star}${t.exact ? '' : '+'}`;
      for (const i of items) name += ` ${i.without ? '-' : '+'}${index.nameOf(i.id)}`;
    }
    return `${or ? 'or ' : ''}${without ? 'not ' : ''}${name}`;
  });
