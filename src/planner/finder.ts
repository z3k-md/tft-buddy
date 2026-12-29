// The planner's one search, and what its four tabs answer for. The bar holds terms (statsTypes.ts)
// and what is typed after them. While something is typed the tabs already answer for the match
// that's lit. Rust works it out from the past ranked boards (crates/link/src/boards/explorer).
// Only what the player types or clicks: no shop, capture or match state (docs/compliance.md).
import { computed, ref, shallowRef, type Ref } from 'vue';
import { useAnswers } from './answers';
import type { PlannerBridge } from './bridge';
import { nameKey, type CatalogIndex } from './catalog';
import type { Explored, OverviewPack, StatsComp, Term } from './statsTypes';
import { mergeTerms, stepTo, toggleTerm } from './terms';
import { TermSearch, type Reading, type TermHit } from './termSearch';

export const FINDER_TABS = ['comps', 'champions', 'items', 'traits'] as const;
export type FinderTab = (typeof FINDER_TABS)[number];

export interface FinderOptions {
  index: Readonly<Ref<CatalogIndex | null>>;
  bridge: Pick<PlannerBridge, 'explore'>;
  /** The stats pack; null without one, and then only the catalog answers. */
  pack: Readonly<Ref<OverviewPack | null>>;
}

/** An answer with the terms it's for. */
export interface Answer {
  terms: Term[];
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
    () => index.value && new TermSearch(index.value, playedUnits(pack.value?.comps ?? []))
  );
  const tab = ref<FinderTab>('comps');
  const terms = shallowRef<Term[]>([]);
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

  const withHit = (h: TermHit) => mergeTerms(terms.value, [...reading.value.done, h.term]);
  /** What the tabs answer for. */
  const question = computed(() => (hit.value ? withHit(hit.value) : terms.value));

  const boards = () => pack.value?.explorer_boards ?? null;
  /** The ranked boards are here to ask. */
  const ranked = computed(() => !!boards());
  const asking = computed(() => ranked.value && question.value.length > 0);
  const answers = useAnswers<Term[], Answer>(
    async (asked) => ({ terms: asked, explored: await bridge.explore(asked) }),
    () => question.value,
    JSON.stringify,
    boards,
    asking
  );
  /** Null for no terms, and until it's known. The last one stays up while the next is worked out. */
  const answer = computed(() => (asking.value ? answers.result.value : null));

  function change(next: Term[]) {
    terms.value = next;
    text.value = '';
  }
  /** Keeps a match as a term. */
  function take(h: TermHit | undefined) {
    if (h) change(withHit(h));
  }
  /** What the search is about, while it's typed too. */
  const settle = () => question.value;
  const toggle = (term: Term) => change(toggleTerm(settle(), term));
  const drop = (at: number) => change(terms.value.filter((_, i) => i !== at));
  /** Takes the last term like this one off. */
  function dropLast(term: Term) {
    const all = settle();
    const at = all.findLastIndex((t) => t.kind === term.kind && t.id === term.id);
    if (at >= 0) change(all.filter((_, i) => i !== at));
  }
  /** The search becomes these terms. */
  function ask(next: Term[], to: FinderTab) {
    change(mergeTerms([], next));
    tab.value = to;
  }
  /** Starts over with just this one; again, with nothing. */
  function only(term: Term, to: FinderTab) {
    const [at, ...more] = terms.value;
    const again = !more.length && at?.kind === term.kind && at.id === term.id;
    if (again) change([]);
    else ask([term], to);
  }
  /** A term's own next one: a star more, or the trait's next breakpoint, round to the first. */
  function turn(at: number) {
    const term = terms.value[at];
    const put = (next: Term) => change(terms.value.map((t, i) => (i === at ? next : t)));
    if (term.kind === 'unit') return put({ ...term, star: (term.star % 3) + 1 });
    if (term.kind !== 'trait') return;
    const steps = index.value?.trait(term.id)?.breakpoints ?? [];
    put({ ...term, count: steps[(steps.indexOf(term.count) + 1) % steps.length] ?? term.count });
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
    const n = FINDER_TABS.length;
    tab.value = FINDER_TABS[(FINDER_TABS.indexOf(tab.value) + by + n) % n];
  }
  /** Esc: the text goes, then the terms; false when there's neither. */
  function back(): boolean {
    if (typed.value) text.value = '';
    else if (terms.value.length) change([]);
    else return false;
    return true;
  }
  /** The name two champions share ("Akali") while neither has been picked. */
  const undecided = computed(() => {
    const [a, b] = hits.value.map((h) => index.value?.unit(h.term.id)?.base_name);
    return !moved.value && a && a === b && nameKey(a) === nameKey(typed.value) ? a : null;
  });
  /** Whether a match goes on the board: a champion or an emblem, typed alone. */
  function addable({ term }: TermHit): boolean {
    if (reading.value.done.length) return false;
    return term.kind === 'unit' || index.value?.item(term.id)?.kind === 'emblem';
  }

  return {
    tab,
    step,
    terms,
    text,
    hits,
    hit,
    lit,
    question,
    ranked,
    answer,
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
    traitTerm,
    move,
    light,
    erase: () => terms.value.length > 0 && (drop(terms.value.length - 1), true),
    back,
    undecided,
    addable,
  };
}
