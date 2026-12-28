// The planner's search: the query and the pinned trait that narrows it, what they find (search.ts,
// then the saved plans and meta comps that match, as the Comps library finds them), and the cursor
// ↑/↓ move through all of it. Enter adds the cursor's unit to the board (or one emblem after "@"),
// and Ctrl+Enter looks it up in Explorer, or whatever else the query is there: an item, a trait at a
// breakpoint, several at once ("kayle ie"). A query naming two variants ("akali") does neither until
// the cursor picks one. On a comp, Enter opens it.
import { computed, ref, watch, type Ref } from 'vue';
import { plural } from './messages';
import { Rank, type Searcher } from './search';
import { findPlans } from './plans';
import { findComps } from './stats';
import type { StatsComp, Term } from './statsTypes';
import { itemTerm, termName, unitTerm } from './terms';
import type { CatalogTrait, CatalogUnit, PlanSummary } from './types';

export interface SearchOptions {
  searcher: Readonly<Ref<Searcher | null>>;
  /** The saved plans, in Rust's order, and the active one's id. */
  plans: Readonly<Ref<readonly PlanSummary[]>>;
  activeId: Readonly<Ref<string>>;
  /** The stats pack's comps; none without a pack. */
  comps: Readonly<Ref<readonly StatsComp[]>>;
  add(unitId: string): void;
  addBonus(traitId: string): void;
  openPlan(planId: string): void;
  addComp(comp: StatsComp): void;
  /** What a line of text is in Explorer; null when it's nothing there. */
  read(line: string): Term[] | null;
  /** Shows Explorer for these terms, or for every match of some text. */
  explore(what: Term[] | string): void;
  /** Says something to the player (a toast). */
  notify(text: string): void;
}

/** What the browser on the left lists. */
interface Results {
  /** The whole roster, the units found, or (after "@") the emblem traits found. */
  mode: 'roster' | 'units' | 'bonus';
  units: CatalogUnit[];
  /** The top unit goes by what was typed, not by a part of its name, a nickname or a trait. */
  named: boolean;
  traits: CatalogTrait[];
  /** A line over the results: the trait or cost they share, or how to pick between variants. */
  note: string | null;
  /** The shop name the best hits share (search.ts): Enter picks none of them. */
  variants: string | null;
}

/** The comps listed under the champions. */
export interface FoundComps {
  saved: PlanSummary[];
  meta: StatsComp[];
}

/** Whether a query looks for comps too: not "@", a cost alone ("4"), or a single letter, which
 * nearly every comp has. */
function seeksComps(query: string): boolean {
  const q = query.trim();
  return q.length > 1 && !q.startsWith('@') && !q.split(/\s+/).every((w) => /^[1-7]$/.test(w));
}

export type Search = ReturnType<typeof useSearch>;

export function useSearch(opts: SearchOptions) {
  const { searcher } = opts;
  const index = computed(() => searcher.value?.index ?? null);
  const query = ref('');
  /** A trait clicked on, by id: only its units are found. */
  const pinned = ref<string | null>(null);
  const pinnedTrait = computed(() =>
    pinned.value ? (index.value?.trait(pinned.value) ?? null) : null
  );
  const cursor = ref(0);
  /** The cursor was moved (arrows, hover, a click) since the query or the pin last changed. */
  const cursorMoved = ref(false);

  const results = computed<Results>(() => {
    const s = searcher.value;
    const idx = index.value;
    const empty: Results = {
      mode: 'roster',
      units: [],
      named: false,
      traits: [],
      note: null,
      variants: null,
    };
    if (!s || !idx) return empty;
    const r = s.search(query.value);
    if (r.mode === 'bonus') return { ...empty, mode: 'bonus', traits: r.traits };
    const pin = pinnedTrait.value;
    const hits = pin ? r.hits.filter((h) => h.unit.traits.includes(pin.id)) : r.hits;
    const found = hits.map((h) => h.unit);
    const blank = !query.value.trim();
    // A pinned trait can leave one of them, and then there is nothing to pick between.
    const alike = found.filter((u) => u.base_name === r.variants).length;
    const variants = alike > 1 ? r.variants : null;
    let note: string | null = null;
    if (variants && !cursorMoved.value) note = `${alike} ${variants}s · ↑/↓ to pick one`;
    else if (pin)
      note = `${pin.name} · ${found.length} ${plural(found.length, 'unit')} · Esc clears`;
    else if (r.traits.length === 1) {
      // Name matches ("ro" finds Aurora) are listed too, but only the trait's units count.
      const t = r.traits[0];
      const n = found.filter((u) => u.traits.includes(t.id)).length;
      note = `${t.name} · ${n} ${plural(n, 'unit')}`;
    } else if (r.cost !== null && r.hits.every((h) => h.rank === Rank.Any))
      note = `${r.cost}-cost units`;
    return {
      ...empty,
      mode: blank && !pin ? 'roster' : 'units',
      units: found,
      named: hits.length > 0 && hits[0].rank <= Rank.Prefix,
      note,
      variants,
    };
  });

  // Apart from `results`: the saved plans change with every edit, which mustn't redo those.
  const comps = computed<FoundComps>(() => {
    const idx = index.value;
    if (!idx || !seeksComps(query.value)) return { saved: [], meta: [] };
    const q = `${query.value} ${pinnedTrait.value?.name ?? ''}`;
    return {
      saved: findPlans(opts.plans.value, q, idx, opts.activeId.value),
      meta: findComps(opts.comps.value, q, idx),
    };
  });

  watch([query, pinned], () => {
    cursor.value = 0;
    cursorMoved.value = false;
  });
  // Another plan starts with nothing pinned.
  watch(opts.activeId, () => (pinned.value = null));

  function clear() {
    query.value = '';
    pinned.value = null;
  }
  /** Esc: the query goes, then the pinned trait; false when there is neither. */
  function back(): boolean {
    if (query.value) query.value = '';
    else if (pinned.value) pinned.value = null;
    else return false;
    return true;
  }

  /** How many rows each section has: the champions (or emblems), the saved plans, the meta comps. */
  const sections = computed(() => {
    const { mode, traits, units } = results.value;
    const { saved, meta } = comps.value;
    return [mode === 'bonus' ? traits.length : units.length, saved.length, meta.length];
  });
  const resultCount = computed(() => sections.value.reduce((a, b) => a + b, 0));
  watch(resultCount, (n) => (cursor.value = Math.max(0, Math.min(cursor.value, n - 1))));

  /** "@": the query searches the traits an emblem grants. */
  const bonusMode = computed(() => query.value.trimStart().startsWith('@'));

  /** Opens the comp in row `i` of those under the champions, which ends the search. */
  function openComp(i: number) {
    const { saved, meta } = comps.value;
    const plan = saved[i];
    const comp = meta[i - saved.length];
    if (plan) opts.openPlan(plan.id);
    else if (comp) opts.addComp(comp);
    else return;
    query.value = '';
  }

  /** The variants found, while none is picked. */
  const undecided = computed(() => {
    const { units, variants } = results.value;
    return !cursorMoved.value && units[0]?.base_name === variants ? variants : null;
  });

  /** What Ctrl+Enter looks up in Explorer, with its name. Enter does too when nothing found can be
   * added. */
  const lookup = computed<{ terms: Term[]; name: string } | null>(() => {
    const idx = index.value;
    const { mode, units, named, traits } = results.value;
    if (!idx || mode === 'roster' || undecided.value) return null;
    const called = (terms: Term[]) => ({
      terms,
      name: terms.map((t) => termName(idx, t)).join(' + '),
    });
    if (mode === 'bonus') {
      const emblem = idx.emblems.find((e) => e.trait.id === traits[cursor.value]?.id);
      return emblem ? called([itemTerm(idx, emblem.item.id)]) : null;
    }
    const unit = units[cursor.value];
    if (!cursorMoved.value && !named) {
      const terms = opts.read(query.value);
      if (terms) return called(terms);
    }
    return unit ? called([unitTerm(idx, unit.id)]) : null;
  });

  /** Adds the cursor's result; false when it added none. A comp opens instead. */
  function addAtCursor(): boolean {
    const r = results.value;
    const i = cursor.value;
    if (r.mode === 'bonus') {
      const t = r.traits[i];
      if (!t) return false;
      opts.addBonus(t.id);
    } else if (r.mode === 'units') {
      const u = r.units[i];
      if (!u) {
        openComp(i - r.units.length);
        return false;
      }
      if (asksWhich()) return false;
      opts.add(u.id);
    } else return false;
    return true;
  }
  function asksWhich(): boolean {
    if (undecided.value) opts.notify(`Two ${undecided.value}s: ↓ to pick one`);
    return !!undecided.value;
  }
  /** Enter: what it adds ends the search. */
  function add() {
    if (!resultCount.value) commit();
    else if (addAtCursor()) query.value = '';
  }
  /** Shift+Enter: the search stays, so more of what it found can follow. */
  function addMore() {
    addAtCursor();
  }
  /** Ctrl+Enter. */
  function commit() {
    const found = lookup.value;
    if (found) {
      query.value = '';
      opts.explore(found.terms);
    } else if (!asksWhich()) openComp(cursor.value - results.value.units.length);
  }
  /** A result clicked with Ctrl: that one, whatever else the query is. */
  function lookUpAt(i: number) {
    hover(i);
    commit();
  }
  /** Ctrl+Shift+Enter: everything the text matches. */
  function commitAll() {
    const text = query.value.trim().replace(/^@/, '');
    if (!text) return;
    query.value = '';
    opts.explore(text);
  }

  /** A result clicked. */
  function pick(i: number) {
    cursor.value = i;
    cursorMoved.value = true;
    addMore();
  }

  /** ↑/↓: the cursor moves, wrapping; the roster has none. */
  function move(step: 1 | -1) {
    const n = resultCount.value;
    if (!n || results.value.mode === 'roster') return;
    cursor.value = (cursor.value + step + n) % n;
    cursorMoved.value = true;
  }

  /** Tab: the cursor goes to the top of the next section with rows (the previous for -1). */
  function jump(step: 1 | -1) {
    if (results.value.mode === 'roster') return;
    const starts: number[] = [];
    let at = 0;
    for (const n of sections.value) {
      if (n) starts.push(at);
      at += n;
    }
    if (starts.length < 2) return;
    const here = starts.findLastIndex((s) => s <= cursor.value);
    cursor.value = starts[(here + step + starts.length) % starts.length];
    cursorMoved.value = true;
  }

  /** The pointer over a result: the cursor follows it, except on the roster. */
  function hover(i: number) {
    if (results.value.mode === 'roster') return;
    cursor.value = i;
    cursorMoved.value = true;
  }

  return {
    query,
    pinned,
    pinnedTrait,
    clear,
    back,
    cursor,
    cursorMoved,
    results,
    comps,
    bonusMode,
    lookup,
    add,
    addMore,
    commit,
    lookUpAt,
    commitAll,
    pick,
    move,
    jump,
    hover,
  };
}
