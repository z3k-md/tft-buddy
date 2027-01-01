// Explorer's search box: what each thing the line can mean would make of the filters.
import { computed, ref, watch, type Ref } from 'vue';
import { MAX_FILTERS, type Term } from '../../contract';
import type { CatalogIndex } from '../catalog';
import type { NameHit, TermSearch } from '../search/termSearch';
import { MAX_HELD } from '../rules/items';
import { cardOf, MAX_ITEMS, termsAlone, twoStars, withTerm, withTerms, type Card } from './cards';
import type { Filters } from './filters';
import { isCounted } from './fromSearch';

export interface Match {
  term: Term;
  kind: NameHit['kind'];
  /** The filters with it, and with all that's typed before it. */
  cards: Card[];
}
interface Typed {
  hits: Match[];
  /** Why there's no room for what's typed; null when there is. */
  full: string | null;
}
const NOTHING: Typed = { hits: [], full: null };

/** What a line that doesn't fit is too many of, at the first of it that has no room. */
function capOf(cards: readonly Card[], [term, ...rest]: readonly Term[]): string {
  const after = withTerm(cards, term);
  if (after) return capOf(after, rest);
  if (term.kind !== 'item' || !term.on) return `${MAX_FILTERS} filters`;
  const named = cards[cardOf(cards, term.on)]?.items.length;
  return `${named === MAX_ITEMS ? MAX_ITEMS : MAX_HELD} items`;
}

function readTyped(
  index: CatalogIndex,
  search: TermSearch,
  cards: readonly Card[],
  text: string
): Typed {
  if (!text.trim()) return NOTHING;
  const read = search.read(text, termsAlone(cards));
  // A line that asks for what can't be answered isn't answered without it.
  if (!read.done.every((h) => isCounted(index, h.term))) return NOTHING;

  /** At the star typed; without one, at the one on their card, or at two. */
  function atStar(term: Extract<Term, { kind: 'unit' }>, typed = false): Term {
    if (typed) return { ...term, exact: true };
    const card = cards[cardOf(cards, term.id)];
    return card && !card.without ? card.term : twoStars(term.id);
  }
  /** An item is on the champion typed before it. An emblem says nothing of who. */
  function placed(line: readonly NameHit[]): Term[] {
    let on: string | null = null;
    return line.map(({ term, numbered }) => {
      if (term.kind === 'unit') {
        on = term.id;
        return atStar(term, numbered);
      }
      if (term.kind !== 'item' || index.item(term.id)?.kind === 'emblem') return term;
      return { ...term, on: term.on ?? on };
    });
  }
  const lines = read.hits.flatMap((h) =>
    h.kind !== 'Comp' && isCounted(index, h.term)
      ? [{ kind: h.kind, terms: placed([...read.done, h]) }]
      : []
  );
  const hits = lines.flatMap(({ kind, terms }) => {
    const after = withTerms(cards, terms);
    return after ? [{ term: terms[terms.length - 1], kind, cards: after }] : [];
  });
  if (hits.length || !lines.length) return { hits, full: null };
  return { hits, full: `${capOf(cards, lines[0].terms)} at most` };
}

export function useTyped(
  index: Readonly<Ref<CatalogIndex | null>>,
  search: Readonly<Ref<TermSearch | null>>,
  { cards, change }: Filters
) {
  const text = ref('');
  /** The match Enter takes. */
  const lit = ref(0);
  watch(text, () => (lit.value = 0), { flush: 'sync' });
  // Taken, or something else was done to the filters instead.
  watch(cards, () => (text.value = ''), { flush: 'sync' });

  const typed = computed(() =>
    index.value && search.value
      ? readTyped(index.value, search.value, cards.value, text.value)
      : NOTHING
  );
  const hits = computed(() => typed.value.hits);
  return {
    text,
    hits,
    full: computed(() => typed.value.full),
    lit,
    take: (hit: Match | undefined = hits.value[lit.value]) => change(hit?.cards ?? null),
    move: (by: 1 | -1) => {
      lit.value = Math.max(0, Math.min(hits.value.length - 1, lit.value + by));
    },
    /** Esc: the text goes; false when there's none. */
    back(): boolean {
      const some = !!text.value;
      text.value = '';
      return some;
    },
  };
}
