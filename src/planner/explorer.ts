// Explorer: the terms in its bar, what is being typed after them, and Rust's answer for all of it
// (crates/link/src/boards/explorer). While something is typed the page already answers for the
// suggestion that's lit. Only what the player types or clicks: no shop, capture or match state.
import { computed, ref, shallowRef, type Ref } from 'vue';
import { useAnswers } from './answers';
import type { PlannerBridge } from './bridge';
import type { CatalogIndex } from './catalog';
import type { CompRow, Explored, Gain, StatsComp, Term } from './statsTypes';
import { mergeTerms, teamOf, termKey, toggleTerm } from './terms';
import { TermSearch, type Reading, type TermHit } from './termSearch';
import type { Hex } from './types';

export interface ExplorerOptions {
  index: Readonly<Ref<CatalogIndex | null>>;
  bridge: Pick<PlannerBridge, 'explore' | 'gains' | 'arrange'>;
  /** The stats pack's comps: they say which champions are played most. */
  comps: Readonly<Ref<readonly StatsComp[]>>;
  /** Which ranked boards are on this PC; null until they're downloaded. */
  boards: () => string | null;
  /** Explorer is on screen. */
  active: Readonly<Ref<boolean>>;
}

/** An answer with the terms it's for. */
export interface Answer {
  terms: Term[];
  explored: Explored;
  /** Where each comp's team would stand in the planner. */
  hexes: ReadonlyMap<CompRow, (Hex | null)[]>;
}
interface Gains {
  /** The terms they add to. */
  terms: Term[];
  byTerm: ReadonlyMap<string, Gain | null>;
}

/** What Ctrl+Enter puts on the board. */
export type Target = { term: Term } | { comp: CompRow };

const NOTHING: Reading = { done: [], hits: [] };
const keyOf = (terms: readonly Term[]) => JSON.stringify(terms);

/** How often each champion is on the pack's usual boards. */
function playedUnits(comps: readonly StatsComp[]): Map<string, number> {
  const played = new Map<string, number>();
  for (const c of comps)
    for (const id of c.lineups.at(-1)?.unit_ids ?? c.core)
      played.set(id, (played.get(id) ?? 0) + c.count);
  return played;
}

export type Explorer = ReturnType<typeof useExplorer>;

export function useExplorer(opts: ExplorerOptions) {
  const { bridge, index } = opts;
  const search = computed(
    () => index.value && new TermSearch(index.value, playedUnits(opts.comps.value))
  );
  const terms = shallowRef<Term[]>([]);
  const typed = ref('');
  /** What is typed: suggestions to pick from, or every match listed on the page. */
  const mode = ref<'suggest' | 'list'>('suggest');
  /** The lit suggestion. */
  const lit = ref(0);
  /** The marked row on the page, a comp's or a match's; -1 for none. */
  const marked = ref(-1);
  /** The comp that's open. */
  const opened = shallowRef<{ key: string; depth: number | null } | null>(null);

  const text = computed({
    get: () => typed.value,
    set: (value) => {
      typed.value = value;
      mode.value = 'suggest';
      lit.value = 0;
      marked.value = -1;
    },
  });
  const reading = computed(() =>
    typed.value.trim() ? (search.value?.read(typed.value, terms.value) ?? NOTHING) : NOTHING
  );
  const suggesting = computed(() => mode.value === 'suggest' && !!typed.value.trim());
  const withHit = (hit: TermHit) => mergeTerms(terms.value, [...reading.value.done, hit.term]);
  /** What the page answers for. */
  const question = computed(() => {
    const { hits } = reading.value;
    if (suggesting.value && hits.length) return withHit(hits[lit.value]);
    return !suggesting.value && hits.length === 1 ? withHit(hits[0]) : terms.value;
  });
  /** Every match, listed in place of the page; null for the page. */
  const matches = computed(() => {
    if (suggesting.value || !typed.value.trim()) return null;
    return reading.value.hits.length === 1 ? null : reading.value.hits;
  });

  const answers = useAnswers<Term[], Answer>(
    async (asked) => {
      const explored = await bridge.explore(asked);
      const rows = explored.comps.flatMap((g) => g.rows);
      const hexes = await bridge.arrange(rows.map(teamOf));
      return { terms: asked, explored, hexes: new Map(rows.map((r, i) => [r, hexes[i]])) };
    },
    () => question.value,
    keyOf,
    opts.boards,
    opts.active
  );
  const answer = answers.result;

  const asksGains = computed(() => opts.active.value && !!reading.value.hits.length);
  const gains = useAnswers<{ on: Term[]; hits: Term[] }, Gains>(
    async ({ on, hits }) => {
      const got = await bridge.gains(on, hits);
      return { terms: on, byTerm: new Map(hits.map((t, i) => [termKey(t), got[i]])) };
    },
    () => ({
      on: mergeTerms(terms.value, reading.value.done),
      hits: reading.value.hits.map((h) => h.term),
    }),
    ({ on, hits }) => keyOf([...on, ...hits]) + on.length,
    opts.boards,
    asksGains
  ).result;
  /** What a hit does to the terms, once it's known. */
  function gainOf(hit: TermHit): Gain | null {
    const known = gains.value;
    const on = mergeTerms(terms.value, reading.value.done);
    if (!known || keyOf(known.terms) !== keyOf(on)) return null;
    return known.byTerm.get(termKey(hit.term)) ?? null;
  }

  /** The comps on the page, in order. */
  const rows = computed(() =>
    matches.value ? [] : (answer.value?.explored.comps.flatMap((g) => g.rows) ?? [])
  );
  /** The open comp's row: it stays open at another depth of its trait. */
  const openRow = computed(() => {
    const at = opened.value;
    const same = rows.value.filter((r) => r.key === at?.key);
    return same.find((r) => (r.depth?.count ?? null) === at?.depth) ?? same.at(0) ?? null;
  });
  const open = (row: CompRow | null) =>
    (opened.value = row && { key: row.key, depth: row.depth?.count ?? null });

  function change(next: Term[]) {
    terms.value = next;
    text.value = '';
  }
  /** Keeps a hit as a term. */
  function take(hit: TermHit | undefined) {
    if (hit) change(withHit(hit));
  }
  const drop = (at: number) => change(terms.value.filter((_, i) => i !== at));
  const toggle = (term: Term) => change(toggleTerm(terms.value, term));
  /** A term's own next one: a star more, or the trait's next breakpoint, round to the first. */
  function turn(at: number) {
    const term = terms.value[at];
    if (term.kind === 'unit') return change(put(at, { ...term, star: (term.star % 3) + 1 }));
    if (term.kind !== 'trait') return;
    const steps = index.value?.trait(term.id)?.breakpoints ?? [];
    const next = steps[(steps.indexOf(term.count) + 1) % steps.length];
    change(put(at, { ...term, count: next ?? term.count }));
  }
  const put = (at: number, term: Term) => terms.value.map((t, i) => (i === at ? term : t));

  /** ←/→: the next breakpoint, of those listed, of the trait typed last. */
  function flip(by: 1 | -1) {
    const at = terms.value.findLastIndex((t) => t.kind === 'trait');
    const term = terms.value[at];
    if (term?.kind !== 'trait') return;
    const depths = answer.value?.explored.depths.find((d) => d.trait_id === term.id);
    const steps = depths?.steps.map((s) => s.count) ?? [];
    const next = steps[steps.indexOf(term.count) + by];
    if (steps.includes(term.count) && next) change(put(at, { ...term, count: next }));
  }

  /** ↑/↓ through the suggestions, else the page's rows. An open comp hands over to the next. */
  function move(by: 1 | -1) {
    const clamp = (n: number, from: number, to: number) => Math.max(from, Math.min(to, n));
    if (suggesting.value) {
      lit.value = clamp(lit.value + by, 0, Math.max(0, reading.value.hits.length - 1));
      return;
    }
    const last = (matches.value ?? rows.value).length - 1;
    marked.value = clamp(marked.value + by, -1, last);
    const row = rows.value[marked.value];
    if (openRow.value && row) open(row);
  }
  function toggleRow(row: CompRow) {
    const was = openRow.value === row;
    open(was ? null : row);
    marked.value = was ? -1 : rows.value.indexOf(row);
  }
  /** Enter: the lit suggestion becomes a term, or the marked row opens. */
  function commit() {
    if (suggesting.value) return take(reading.value.hits[lit.value]);
    if (typed.value.trim())
      return take(reading.value.hits[Math.max(0, matches.value ? marked.value : 0)]);
    const row = rows.value[marked.value];
    if (row) toggleRow(row);
  }
  /** Shift+Enter: everything the text matches. */
  function list() {
    if (!typed.value.trim()) return;
    mode.value = 'list';
    marked.value = -1;
  }
  /** Tab takes the suggestion, as it completes the text. */
  function jump() {
    if (suggesting.value) commit();
  }
  /** Esc: the text goes, then the open comp, then the terms; false when there's nothing. */
  function back(): boolean {
    if (typed.value) text.value = '';
    else if (openRow.value) open(null);
    else if (terms.value.length) change([]);
    else return false;
    return true;
  }
  /** What Ctrl+Enter is for: the lit hit, else the marked or open comp. */
  const target = computed<Target | null>(() => {
    if (typed.value.trim()) {
      const at = suggesting.value ? lit.value : Math.max(0, marked.value);
      const hit = reading.value.hits[at];
      return hit ? { term: hit.term } : null;
    }
    const comp = rows.value[marked.value] ?? openRow.value;
    return comp ? { comp } : null;
  });

  /** Starts over with these terms, or with every match of some text. */
  function start(from: Term[] | string) {
    opened.value = null;
    change(typeof from === 'string' ? [] : mergeTerms([], from));
    if (typeof from !== 'string') return;
    text.value = from;
    list();
  }
  /** What a line of text is, from nothing. */
  function read(line: string): Term[] | null {
    const got = line.trim() ? search.value?.read(line, []) : null;
    const hit = got?.hits[0];
    return got && hit ? mergeTerms([], [...got.done, hit.term]) : null;
  }

  return {
    terms,
    text,
    reading,
    suggesting,
    lit,
    matches,
    marked,
    answer,
    error: answers.error,
    busy: answers.busy,
    retry: answers.retry,
    gainOf,
    openRow,
    toggleRow,
    take,
    drop,
    turn,
    toggle,
    flip,
    move,
    commit,
    list,
    jump,
    erase: () => terms.value.length && drop(terms.value.length - 1),
    back,
    target,
    start,
    read,
  };
}
