// The planner's one search, and what its tabs answer for: the four there always are, and Top, the
// best of each, while something is searched. The bar holds terms (statsTypes.ts) and what is typed
// after them. While something is typed the tabs already answer for the match
// that's lit. Rust works it out from the past ranked boards (crates/link/src/boards/explorer).
// Only what the player types or clicks: no shop, capture or match state (docs/compliance.md).
import { computed, ref, shallowRef, watch, type Ref } from 'vue';
import { useAnswers } from '../answers';
import type { PlannerBridge } from '../contract/bridge';
import { nameKey, type CatalogIndex } from '../catalog';
import { averageAt, LEVELS, toggleLevel } from '../levels';
import type {
  Explored,
  LevelCell,
  Levels,
  OverviewPack,
  StatsComp,
  Term,
} from '../contract/statsTypes';
import { joinTerms, letGo, stepTo, toggleTerm, unitsOf, unitTerm } from '../terms';
import { TermSearch, type Reading, type TermHit } from './termSearch';

const BROWSE_TABS = ['champions', 'comps', 'items', 'traits'] as const;
type BrowseTab = (typeof BROWSE_TABS)[number];
export type FinderTab = 'top' | BrowseTab;

/** Which of a champion's items are listed. */
export const ITEM_KINDS = ['craftable', 'artifacts', 'radiants'] as const;
export type ItemKinds = (typeof ITEM_KINDS)[number];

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

const NOTHING: Reading = { done: [], hits: [] };

/** How often each champion is on the pack's usual boards. */
function playedUnits(comps: readonly StatsComp[]): Map<string, number> {
  const played = new Map<string, number>();
  for (const c of comps)
    for (const id of c.lineups.at(-1)?.unit_ids ?? c.core)
      played.set(id, (played.get(id) ?? 0) + c.count);
  return played;
}

export type Finder = ReturnType<typeof useFinder>;

export function useFinder({ index, bridge, pack }: FinderOptions) {
  const search = computed(
    () =>
      index.value &&
      new TermSearch(index.value, playedUnits(pack.value?.comps ?? []), pack.value?.comps)
  );
  const terms = shallowRef<Term[]>([]);
  /** The final levels picked: they stay while the terms change. */
  const levels = shallowRef<Levels | null>(null);
  const typed = ref('');
  /** The lit match, and whether the player moved to it. */
  const lit = ref(0);
  const moved = ref(false);

  const text = computed({
    get: () => typed.value,
    set: (value) => {
      typed.value = value;
      lit.value = 0;
      moved.value = false;
    },
  });
  /** Something is searched, and there are stats to say more of it than its name. */
  const searching = computed(
    () => !!pack.value && (terms.value.length > 0 || !!typed.value.trim())
  );
  /** The tab that's up while something is searched, and the one to go back to after. */
  const found = ref<FinderTab>('top');
  const browsed = ref<BrowseTab>('champions');
  const tab = computed<FinderTab>({
    get: () => (searching.value ? found.value : browsed.value),
    set: (to) => {
      if (searching.value) found.value = to;
      else if (to !== 'top') browsed.value = to;
    },
  });
  const tabs = computed<readonly FinderTab[]>(() =>
    searching.value ? ['top', ...BROWSE_TABS] : BROWSE_TABS
  );
  /** The same in every tab, and from one champion to the next. */
  const itemKind = ref<ItemKinds>('craftable');
  // Typing starts at the top; something clicked in a tab is about that tab.
  watch(
    searching,
    (on) => {
      if (!on) return;
      found.value = typed.value.trim() ? 'top' : browsed.value;
      itemKind.value = 'craftable';
    },
    { flush: 'sync' }
  );

  const reading = computed<Reading>(() => {
    const idx = index.value;
    const read = typed.value.trim() && search.value?.read(typed.value, terms.value);
    if (!read || !idx) return NOTHING;
    if (pack.value) return read;
    // Without stats an item says nothing, unless it goes on the board.
    const says = ({ term }: TermHit) =>
      term.kind === 'unit' || term.kind === 'trait' || idx.item(term.id)?.kind === 'emblem';
    return { ...read, hits: read.hits.filter(says) };
  });
  const hits = computed(() => reading.value.hits);
  const hit = computed<TermHit | undefined>(() => hits.value[lit.value]);

  const join = (to: readonly Term[], more: readonly Term[]) =>
    index.value ? joinTerms(index.value, to, more) : [...to];
  /** A comp's name is all of what's typed. */
  const withHit = (h: TermHit) =>
    join(terms.value, h.comp ? [h.term] : [...reading.value.done, h.term]);
  /** What the tabs answer for. */
  const question = computed(() => (hit.value ? withHit(hit.value) : terms.value));

  const boards = () => pack.value?.explorer_boards ?? null;
  /** The ranked boards are here to ask. */
  const ranked = computed(() => !!boards());
  const filters = (q: Question) => q.terms.length > 0 || !!q.levels;
  const asking = computed(
    () => ranked.value && filters({ terms: question.value, levels: levels.value })
  );
  // With nothing searched too: how all the games went by final level.
  const answers = useAnswers<Question, Answer>(
    async (asked) => ({ ...asked, explored: await bridge.explore(asked.terms, asked.levels) }),
    () => ({ terms: question.value, levels: levels.value }),
    JSON.stringify,
    boards,
    ranked
  );
  /** Null for nothing searched, and until it's known. The last one stays up while the next is
   * worked out. */
  const answer = computed(() => {
    const last = answers.result.value;
    return asking.value && last && filters(last) ? last : null;
  });

  /** How all the games went by level, whatever is searched since. */
  const everyone = shallowRef<LevelCell[]>([]);
  watch(answers.result, (last) => {
    if (last && !last.terms.length) everyone.value = last.explored.levels.all;
  });
  // Other boards, other games.
  watch(boards, () => (everyone.value = []), { flush: 'sync' });

  function change(next: Term[]) {
    terms.value = letGo(next);
    text.value = '';
  }
  /** Keeps a match as a term. */
  function take(h: TermHit | undefined) {
    if (h) change(withHit(h));
  }
  /** What the search is about, while it's typed too. */
  const settle = () => question.value;
  const toggle = (term: Term) => index.value && change(toggleTerm(index.value, settle(), term));
  const drop = (at: number) => change(terms.value.filter((_, i) => i !== at));
  /** Takes the last term like this one off. */
  function dropLast(term: Term) {
    const all = settle();
    const at = all.findLastIndex((t) => t.kind === term.kind && t.id === term.id);
    if (at >= 0) change(all.filter((_, i) => i !== at));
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
  /** A champion of the search at `star`; three is the most there is, so it's never only that. */
  const withStar = (id: string, star: number, exact: boolean) =>
    settle().map((t) =>
      t.kind === 'unit' && t.id === id ? { ...t, star, exact: exact && star < 3 } : t
    );
  const isExactly = (id: string, star: number) =>
    unitsOf(question.value).some((u) => u.id === id && u.star === star && (u.exact || star === 3));
  /** Its usual star or better again. */
  function anyStar(id: string) {
    const usual = index.value && unitTerm(index.value, id);
    return usual?.kind === 'unit' ? withStar(id, usual.star, false) : settle();
  }
  /** One star of a champion's, or its usual one again. */
  function pickStar(id: string, star: number) {
    change(isExactly(id, star) ? anyStar(id) : withStar(id, star, true));
  }
  /** One of `LEVELS`, clicked. */
  const pickLevel = (at: number) => (levels.value = toggleLevel(levels.value, at));
  /** One star at one level, or neither again. */
  function pickCell(id: string, star: number, at: number) {
    const { from, to } = LEVELS[at];
    const again = isExactly(id, star) && levels.value?.from === from && levels.value.to === to;
    levels.value = again ? null : { from, to };
    change(again ? anyStar(id) : withStar(id, star, true));
  }

  /** A term's own next one: a star more, the trait's next breakpoint or who holds the item, round
   * to the first. */
  function turn(at: number) {
    const term = terms.value[at];
    const put = (next: Term) => change(terms.value.map((t, i) => (i === at ? next : t)));
    if (term.kind === 'unit') {
      const star = (term.star % 3) + 1;
      return put({ ...term, star, exact: term.exact && star < 3 });
    }
    if (term.kind === 'item') {
      const holders = [...new Set(unitsOf(terms.value).map((u) => u.id)), null];
      return put({ ...term, on: holders[(holders.indexOf(term.on) + 1) % holders.length] });
    }
    if (term.kind !== 'trait') return;
    const steps = index.value?.trait(term.id)?.breakpoints ?? [];
    put({ ...term, count: steps[(steps.indexOf(term.count) + 1) % steps.length] ?? term.count });
  }
  /** A champion at its star or better, or at exactly it. */
  function turnExact(at: number) {
    const term = terms.value[at];
    if (term.kind === 'unit') change(withStar(term.id, term.star, !term.exact));
  }
  /** A trait clicked where the plan has `count` of it: the breakpoint that reaches. */
  function traitTerm(id: string, count: number): Term | null {
    const idx = index.value;
    return idx && !idx.trait(id)?.unique
      ? { kind: 'trait', id, count: stepTo(idx, id, count) }
      : null;
  }

  /** ↑/↓ through the matches; false at their end. */
  function move(by: 1 | -1): boolean {
    const to = lit.value + by;
    if (to < 0 || to >= hits.value.length) return false;
    light(to);
    return true;
  }
  /** The match the pointer chose. */
  function light(at: number) {
    lit.value = at;
    moved.value = true;
  }
  function step(by: 1 | -1) {
    const all = tabs.value;
    tab.value = all[(all.indexOf(tab.value) + by + all.length) % all.length];
  }
  /** Esc: the text goes, then the terms and levels; false when there's none. */
  function back(): boolean {
    if (typed.value) text.value = '';
    else if (terms.value.length || levels.value) {
      levels.value = null;
      change([]);
    } else return false;
    return true;
  }
  /** The name two champions share ("Akali") while neither has been picked. */
  const undecided = computed(() => {
    const [a, b] = hits.value.map((h) => index.value?.unit(h.term.id)?.base_name);
    return !moved.value && a && a === b && nameKey(a) === nameKey(typed.value) ? a : null;
  });
  /** Whether a match goes on the board: a champion or an emblem, typed alone. */
  function addable({ term, comp }: TermHit): boolean {
    if (comp || reading.value.done.length) return false;
    return term.kind === 'unit' || index.value?.item(term.id)?.kind === 'emblem';
  }

  return {
    search,
    tab,
    tabs,
    step,
    itemKind,
    showItems: (kind: ItemKinds) => (itemKind.value = kind),
    terms,
    text,
    hits,
    hit,
    lit,
    question,
    levels,
    ranked,
    answer,
    /** What any game at the levels picked averages; null for all of them. */
    par: computed(() => levels.value && averageAt(everyone.value, levels.value)),
    /** How the games searched for went by final level; null until it's known. */
    grid: computed(() => (ranked.value ? (answers.result.value?.explored.levels ?? null) : null)),
    error: computed(() => (asking.value ? answers.error.value : '')),
    busy: answers.busy,
    retry: answers.retry,
    take,
    toggle,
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
    move,
    light,
    erase: () => terms.value.length > 0 && (drop(terms.value.length - 1), true),
    back,
    undecided,
    addable,
  };
}
