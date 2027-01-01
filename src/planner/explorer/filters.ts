// Explorer's filters while the player puts them together: the cards (cards.ts) and the final levels.
// A change there's no room for isn't made.
import { shallowRef, type Ref } from 'vue';
import type { Levels, Term } from '../../contract';
import type { CatalogIndex } from '../catalog';
import { toggleLevel } from '../rules/levels';
import {
  cardOf,
  dropCard,
  givenTo,
  joinCard,
  moveCard,
  twoStars,
  unitsAlone,
  withItem,
  withTerm,
  withTerms,
  type Card,
} from './cards';
import { cardsFor } from './fromSearch';

export type Filters = ReturnType<typeof useFilters>;

export function useFilters(index: Readonly<Ref<CatalogIndex | null>>) {
  const cards = shallowRef<Card[]>([]);
  const levels = shallowRef<Levels | null>(null);

  function change(next: Card[] | null) {
    if (next) cards.value = next;
  }
  const put = (at: number, card: Partial<Card>) =>
    change(cards.value.with(at, { ...cards.value[at], ...card }));
  const drop = (at: number) => change(dropCard(cards.value, at));

  /** The trait's next breakpoint. */
  function turn(at: number) {
    const { term } = cards.value[at];
    if (term.kind !== 'trait') return;
    const steps = index.value?.trait(term.id)?.breakpoints ?? [];
    const count = steps[(steps.indexOf(term.count) + 1) % steps.length] ?? term.count;
    put(at, { term: { ...term, count } });
  }

  function hold(at: number, id: string, without = false) {
    const items = withItem(cards.value[at].items, id, without);
    if (items) put(at, { items });
  }
  /** So that it can be held or not. */
  const clearItem = (at: number, nth: number) =>
    put(at, { items: cards.value[at].items.toSpliced(nth, 1) });

  const withUnits = (ids: readonly string[]) => {
    const there = unitsAlone(cards.value);
    return withTerms(cards.value, ids.filter((id) => !there.includes(id)).map(twoStars));
  };
  const addUnits = (ids: readonly string[]) => change(withUnits(ids));

  return {
    cards,
    levels,
    change,
    put,
    drop,
    turn,
    hold,
    clearItem,
    add: (term: Term, without = false) => change(withTerm(cards.value, term, without)),
    canAdd: (term: Term, without = false) => !!withTerm(cards.value, term, without),
    /** Wanted, or left out. What a champion was wanted with is kept. */
    flip: (at: number) => put(at, { without: !cards.value[at].without }),
    join: (at: number) => change(joinCard(cards.value, at)),
    carry: (from: number, to: number) => change(moveCard(cards.value, from, to)),
    /** All of them, those that aren't there yet. */
    addUnits,
    canAddUnits: (ids: readonly string[]) => !!withUnits(ids),
    /** A champion as a filter of its own, or no longer. */
    toggleUnit(id: string) {
      const at = cardOf(cards.value, id);
      if (at >= 0 && !cards.value[at].without) drop(at);
      else addUnits([id]);
    },
    /** The items on anyone, on this champion. */
    giveTo: (id: string) => change(givenTo(cards.value, id)),
    canGive: (id: string) => !!givenTo(cards.value, id),
    /** The last champion's last item, or the last card. */
    erase() {
      const at = cards.value.length - 1;
      const last = cards.value.at(-1);
      if (last?.items.length && !last.without) clearItem(at, last.items.length - 1);
      else if (last) drop(at);
    },
    pickLevel: (column: number) => (levels.value = toggleLevel(levels.value, column)),
    /** What is searched for, in place of what's there. */
    start(terms: readonly Term[], finalLevels: Levels | null) {
      if (!index.value) return;
      levels.value = finalLevels;
      change(cardsFor(index.value, terms));
    },
    clear() {
      levels.value = null;
      change([]);
    },
  };
}
