// The planner's one search, and what its tabs answer for. The bar holds terms (`Term`) and what is
// typed after them, and while something is, the tabs already answer for the match that's lit. Rust
// works it out from the past ranked boards (crates/link/src/boards/explorer).
// Only what the player types or clicks: no shop, capture or match state (docs/compliance.md).
import { computed, ref, shallowRef, watch, type Ref } from 'vue';
import { useAnswers } from '../answers';
import type { PlannerBridge } from '../bridge';
import type { CatalogIndex } from '../catalog';
import { averageAt, LEVELS, toggleLevel } from '../rules/levels';
import type { Explored, ItemKind, LevelCell, Levels, OverviewPack, Term } from '../../contract';
import { joinTerms, letGo, stepTo, pickTerm } from '../rules/terms';
import { useMatches } from './matches';
import { useTabs, type FinderTab } from './tabs';
import type { TermHit } from '../search/termSearch';
import { atStar, atUsualStar, isAtStar, nextTerm } from './turn';

/** The kinds of a champion's items, listed one at a time. */
export type HeldKind = Extract<ItemKind, 'completed' | 'artifact' | 'radiant'>;

export interface FinderOptions {
  index: Readonly<Ref<CatalogIndex | null>>;
  bridge: Pick<PlannerBridge, 'explore'>;
  /** The stats pack; null without one, and then only the catalog answers. */
  pack: Readonly<Ref<OverviewPack | null>>;
}

/** What the ranked boards are asked for. */
interface Question {
  terms: Term[];
  /** Null for all. */
  levels: Levels | null;
}
/** An answer with what it's for. */
export interface Answer extends Question {
  explored: Explored;
}

export type Finder = ReturnType<typeof useFinder>;

export function useFinder({ index, bridge, pack }: FinderOptions) {
  const terms = shallowRef<Term[]>([]);
  /** The final levels picked: they stay while the terms change. */
  const levels = shallowRef<Levels | null>(null);
  const { termsOf, ...matches } = useMatches(index, pack, terms);
  const { text, hit } = matches;

  const typed = () => !!text.value.trim();
  /** Something is searched, and there are stats to say more of it than its name. */
  const searching = computed(() => !!pack.value && (terms.value.length > 0 || typed()));
  const { tab, tabs, step } = useTabs(searching, typed);
  /** The same in every tab, and from one champion to the next. */
  const itemKind = ref<HeldKind>('completed');
  watch(searching, (on) => on && (itemKind.value = 'completed'), { flush: 'sync' });

  const join = (to: readonly Term[], more: readonly Term[]) =>
    index.value ? joinTerms(index.value, to, more) : [...to];
  const withHit = (h: TermHit) => join(terms.value, termsOf(h));
  /** What the search is about, and the tabs answer for. */
  const question = computed(() => (hit.value ? withHit(hit.value) : terms.value));

  const boards = () => pack.value?.explorer_boards ?? null;
  /** The ranked boards are here to ask. */
  const ranked = computed(() => !!boards());
  const filters = (q: Question) => q.terms.length > 0 || !!q.levels;
  const asking = computed(
    () => ranked.value && filters({ terms: question.value, levels: levels.value })
  );
  /** How all the games went by final level, whatever is searched: what those at the levels picked are
   * held against. */
  const everyone = useAnswers<null, LevelCell[]>({
    question: () => null,
    ask: async () => (await bridge.explore([], null)).levels.all,
    boards,
    active: computed(() => ranked.value && !!levels.value),
  });
  // With nothing searched too, for the grid of levels.
  const answers = useAnswers<Question, Answer>({
    question: () => ({ terms: question.value, levels: levels.value }),
    ask: async (q) => ({ ...q, explored: await bridge.explore(q.terms, q.levels) }),
    boards,
    active: ranked,
  });
  /** Null for nothing searched, and until it's known. The last one stays up while the next is
   * worked out. */
  const answer = computed(() => {
    const last = answers.result.value;
    return asking.value && last && filters(last) ? last : null;
  });

  function change(next: Term[]) {
    terms.value = letGo(next);
    text.value = '';
  }
  /** Keeps a match as a term. */
  function take(h: TermHit | undefined) {
    if (h) change(withHit(h));
  }
  /** A term clicked on the page. */
  const pick = (term: Term) => index.value && change(pickTerm(index.value, question.value, term));
  /** Takes a term off; what's typed after it stays. */
  const drop = (at: number) => (terms.value = letGo(terms.value.toSpliced(at, 1)));
  /** Takes the last term like this one off. */
  function dropLast(term: Term) {
    const at = question.value.findLastIndex((t) => t.kind === term.kind && t.id === term.id);
    if (at >= 0) change(question.value.toSpliced(at, 1));
  }
  /** The search becomes these terms. */
  function ask(next: Term[], to: FinderTab) {
    change(join([], next));
    tab.value = to;
  }
  /** Starts over with just this one; again, with nothing. */
  function only(term: Term, to: FinderTab) {
    const [at, ...more] = terms.value;
    const again = !more.length && at?.kind === term.kind && at.id === term.id;
    if (again) change([]);
    else ask([term], to);
  }
  const onlyStar = (id: string, star: number) => change(atStar(question.value, id, star, true));
  const usualStar = (id: string) =>
    index.value && change(atUsualStar(index.value, question.value, id));
  /** One star of a champion's, or its usual one or better again. */
  const pickStar = (id: string, star: number) =>
    isAtStar(question.value, id, star) ? usualStar(id) : onlyStar(id, star);
  /** One of `LEVELS`, clicked. */
  const pickLevel = (at: number) => (levels.value = toggleLevel(levels.value, at));
  /** One star at one level, or neither again. */
  function pickCell(id: string, star: number, at: number) {
    const { from, to } = LEVELS[at];
    const there = levels.value?.from === from && levels.value.to === to;
    const again = there && isAtStar(question.value, id, star);
    levels.value = again ? null : { from, to };
    if (again) usualStar(id);
    else onlyStar(id, star);
  }

  /** A term turned to its next one; what's typed after it stays. */
  function turn(at: number) {
    const next = index.value && nextTerm(index.value, terms.value, at);
    if (next) terms.value = terms.value.with(at, next);
  }
  /** A champion at its star or better, or at exactly it. */
  function turnExact(at: number) {
    const term = terms.value[at];
    if (term.kind === 'unit') terms.value = atStar(terms.value, term.id, term.star, !term.exact);
  }
  /** A trait clicked where the plan has `count` of it: the breakpoint that reaches. */
  function traitTerm(id: string, count: number): Term | null {
    const idx = index.value;
    return idx && idx.trait(id)?.kind !== 'unique'
      ? { kind: 'trait', id, count: stepTo(idx, id, count) }
      : null;
  }

  /** Takes the last term off; false when there's none. */
  function erase(): boolean {
    if (!terms.value.length) return false;
    drop(terms.value.length - 1);
    return true;
  }
  /** Esc: the text goes, then the terms and levels; false when there's none. */
  function back(): boolean {
    if (text.value) text.value = '';
    else if (terms.value.length || levels.value) {
      levels.value = null;
      change([]);
    } else return false;
    return true;
  }

  return {
    ...matches,
    tab,
    tabs,
    step,
    itemKind,
    showItems: (kind: HeldKind) => (itemKind.value = kind),
    terms,
    question,
    levels,
    ranked,
    answer,
    /** What any game at the levels picked averages; null for all of them. */
    par: computed(() => levels.value && averageAt(everyone.result.value ?? [], levels.value)),
    /** How the games searched for went by final level; null until it's known. */
    grid: computed(() => (ranked.value ? (answers.result.value?.explored.levels ?? null) : null)),
    error: computed(() => (asking.value ? answers.error.value : '')),
    busy: answers.busy,
    retry: answers.retry,
    take,
    pick,
    drop,
    dropLast,
    ask,
    only,
    turn,
    turnExact,
    pickStar,
    pickLevel,
    pickCell,
    traitTerm,
    erase,
    back,
  };
}
