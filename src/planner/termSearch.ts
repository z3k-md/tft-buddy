// The planner's search: everything the player can type into it, by name, by what players call it
// ("ie", "bt", "tf"), its initials or a word of it, with a typo or two forgiven when nothing fits as
// typed. One line can hold several things ("yone ie gunb"), a star ("yone 3") and a trait at a
// breakpoint ("6 slayer"), or start a ranked comp's name ("jazz jinx"). "@" finds emblems alone.
// Precomputed per catalog; runs per keystroke.
import { nameKey, type CatalogIndex } from './catalog';
import { initials, nicknames, words } from './search';
import type { StatsComp, Term } from './statsTypes';
import { itemTerm, mergeTerms, stepTo, termName, unitTerm } from './terms';
import type { ItemKind } from './types';

/** Item names players shorten to something other than their initials, or whose initials
 * another shares. */
const ITEM_NICKNAMES: Readonly<Record<string, readonly string[]>> = {
  Bloodthirster: ['bt'],
  Deathblade: ['db'],
  "Dragon's Claw": ['dclaw'],
  'Giant Slayer': ['gs'],
  "Guinsoo's Rageblade": ['grb', 'rageblade'],
  'Jeweled Gauntlet': ['jeweled', 'jewelled'],
  Quicksilver: ['qss'],
  "Rabadon's Deathcap": ['dcap', 'rab'],
  'Spear of Shojin': ['sos'],
  'B.F. Sword': ['sword', 'bf'],
  'Recurve Bow': ['bow'],
  'Needlessly Large Rod': ['rod', 'nlr'],
  'Tear Of The Goddess': ['tear'],
  'Chain Vest': ['vest', 'armor'],
  'Negatron Cloak': ['cloak', 'negatron'],
  "Giant's Belt": ['belt'],
  'Sparring Gloves': ['glove', 'gloves'],
  Spatula: ['spat'],
  'Frying Pan': ['pan'],
};

const ITEM_KINDS: Record<ItemKind, string> = {
  completed: 'Item',
  component: 'Component',
  emblem: 'Emblem',
  radiant: 'Radiant',
  artifact: 'Artifact',
  special: 'Item',
};
/** Which of two equal matches comes first. */
const ORDER = ['Champion', 'Item', 'Component', 'Trait', 'Emblem', 'Radiant', 'Artifact'];
/** The most hits offered, and how many of them comps. */
const HITS = 5;
const COMPS = 3;

export interface TermHit {
  term: Term;
  /** "Kayle", "5 Pentakill". */
  name: string;
  kind: string;
  /** The key of the ranked comp it is; its term is who carries it. */
  comp?: string;
}

/** What a line means: the terms finished on the way, and what the rest of it could be. */
export interface Reading {
  done: Term[];
  hits: TermHit[];
}
const NOTHING: Reading = { done: [], hits: [] };

interface Entry extends TermHit {
  /** How much it's played: of two equal matches, the more played first. */
  played: number;
  key: string;
  words: string[];
  nicks: readonly string[];
  /** "ie"; empty for a single word. */
  initials: string;
}

/** How a word fits, best first. */
const Rank = { Exact: 0, Nickname: 1, Initials: 2, Prefix: 3, Word: 4, Substring: 5 } as const;

const COUNT = /^\d{1,2}$/;

export class TermSearch {
  private entries: Entry[];
  /** The champions typed with a star. */
  private starred = new WeakSet<Term>();
  private comps: { hit: TermHit; key: string }[];

  /** `played`: how often each champion is, by id. `comps`: the ranked ones, best first. */
  constructor(
    private index: CatalogIndex,
    played: ReadonlyMap<string, number> = new Map(),
    comps: readonly StatsComp[] = []
  ) {
    this.comps = comps.flatMap(({ key, name, carries, core, lineups }) => {
      const carry = [...carries, ...core].find((id) => index.unit(id));
      if (!carry || !lineups.length) return [];
      const hit = { term: unitTerm(index, carry), name, kind: 'Comp', comp: key };
      return [{ hit, key: nameKey(name) }];
    });
    const entry = (term: Term, name: string, kind: string): Entry => {
      // "Radiant IE": a radiant goes by what its item is called.
      const plain = words(name.replace(/^Radiant /, ''));
      const short = plain.length > 1 && kind !== 'Emblem' && kind !== 'Trait';
      return {
        term,
        name,
        kind,
        played: played.get(term.id) ?? 0,
        key: nameKey(name),
        // "Slayer spat".
        words: kind === 'Emblem' ? [...words(name), 'spatula'] : words(name),
        nicks: kind === 'Champion' ? nicknames(name) : (ITEM_NICKNAMES[name] ?? []),
        initials: short ? initials(plain) : '',
      };
    };
    this.entries = [
      ...index.units.map((u) => entry(unitTerm(index, u.id), u.name, 'Champion')),
      ...index.catalog.items.map(({ id, name, kind }) =>
        entry(itemTerm(index, id), name, ITEM_KINDS[kind])
      ),
      ...index.traits
        .filter((t) => !t.unique && t.breakpoints.length)
        .map((t) =>
          entry(
            { kind: 'trait', id: t.id, count: t.breakpoints[1] ?? t.breakpoints[0] },
            t.name,
            'Trait'
          )
        ),
    ];
  }

  /** What `text` means after `terms`. A trait offers each of its breakpoints, and a bare number is
   * a breakpoint of the trait already there. */
  read(text: string, terms: readonly Term[]): Reading {
    const [, emblem] = /^\s*@(.*)$/.exec(text) ?? [];
    if (emblem !== undefined) return { done: [], hits: this.emblems(emblem) };
    if (COUNT.test(text.trim())) return { done: [], hits: this.steps(Number(text), terms) };
    const typed = text.trim().split(/\s+/).filter(Boolean);
    // Typos are forgiven only when the line is nothing as typed: "kayle ie" isn't a "Kayle".
    const exact = this.line(typed, false);
    const { done, hits } = exact.hits.length ? exact : this.line(typed, true);
    const there = (h: TermHit) =>
      h.term.kind === 'unit' && mergeTerms(terms, [h.term]).every((t, i) => same(t, terms[i]));
    const fresh = hits.filter((h) => !there(h));
    // Without a number, the first trait found stands open.
    let open = !/\d/.test(text);
    const all = (fresh.length ? fresh : hits).flatMap((h) => {
      if (h.term.kind !== 'trait') return [h];
      const { id, count } = h.term;
      const counts = open ? this.index.trait(id)!.breakpoints : [count];
      open = false;
      return counts.map((n) => this.trait(id, n));
    });
    // "beach pop" is the trait; "beach pop a" is nothing else's name.
    const named = exact.hits.length && !exact.done.length ? [] : this.named(text);
    return { done, hits: [...named, ...all].slice(0, HITS) };
  }

  /** Whether a term read from a line had its star typed, not just the usual one. */
  hasStar(term: Term): boolean {
    return this.starred.has(term);
  }

  /** The comps whose name starts like this. */
  private named(text: string): TermHit[] {
    const key = nameKey(text);
    if (key.length < 3) return [];
    return this.comps
      .filter((c) => c.key.startsWith(key))
      .slice(0, COMPS)
      .map((c) => c.hit);
  }

  /** The emblems a name finds; all of them for none, as far as they fit. */
  private emblems(name: string): TermHit[] {
    const whole = nameKey(name);
    const found = this.ranked((e) =>
      e.kind !== 'Emblem' ? null : whole ? wordRank(e, whole) : Rank.Exact
    );
    return found.slice(0, HITS).map(({ term, name, kind }) => ({ term, name, kind }));
  }

  /** The traits typed at `n`, the last first; with none, those of the champions typed that have
   * such a breakpoint. */
  private steps(n: number, terms: readonly Term[]): TermHit[] {
    const typed = terms.flatMap((t) => (t.kind === 'trait' ? [t.id] : [])).reverse();
    const theirs = terms.flatMap((t) => this.index.unit(t.id)?.traits ?? []);
    const open = [...new Set(theirs)].filter((id) => {
      const trait = this.index.trait(id);
      return trait && !trait.unique && trait.breakpoints.includes(n);
    });
    return (typed.length ? typed : open).map((id) => this.trait(id, n));
  }

  private trait(id: string, n: number): TermHit {
    const term: Term = { kind: 'trait', id, count: stepTo(this.index, id, n) };
    return { term, name: termName(this.index, term), kind: 'Trait' };
  }

  private line(typed: readonly string[], forgive: boolean): Reading {
    if (!typed.length) return NOTHING;
    const last = typed.length - 1;
    const text = (from: number, to?: number) => this.find(typed.slice(from, to), forgive);
    const traits = (hits: TermHit[], n: string) =>
      hits.flatMap((h) => (h.term.kind === 'trait' ? [this.trait(h.term.id, Number(n))] : []));
    if (last && COUNT.test(typed[0])) {
      const hits = traits(text(1), typed[0]);
      if (hits.length) return { done: [], hits };
    }
    if (last && COUNT.test(typed[last])) {
      const n = Number(typed[last]);
      const hits = text(0, last).map((h): TermHit => {
        if (h.term.kind === 'trait') return this.trait(h.term.id, n);
        if (h.term.kind !== 'unit' || n < 1 || n > 3) return h;
        const term: Term = { ...h.term, star: n };
        this.starred.add(term);
        return { ...h, term };
      });
      if (hits.length) return { done: [], hits };
    }
    // "kayle 5 pentakill", "kayle pentakill 5": the number goes with the trait beside it.
    for (let k = 1; k <= last; k++) {
      if (!COUNT.test(typed[k])) continue;
      const left = this.line(typed.slice(0, k), forgive);
      const after = traits(text(k + 1), typed[k]);
      if (after.length && left.hits.length)
        return { done: [...left.done, left.hits[0].term], hits: after };
      const before = traits(left.hits.slice(0, 1), typed[k]);
      if (k === last && left.done.length && before.length) return { done: left.done, hits: before };
    }
    const whole = text(0);
    if (whole.length) return { done: [], hits: whole };
    // The longest name at the end first: "kayle infinity edge" ends in two words.
    for (let k = 1; k <= last; k++) {
      const right = text(k);
      const left = right.length ? this.line(typed.slice(0, k), forgive) : NOTHING;
      if (left.hits.length) return { done: [...left.done, left.hits[0].term], hits: right };
    }
    return NOTHING;
  }

  /** Everything one name can mean, best first. */
  private find(typed: readonly string[], forgive: boolean): TermHit[] {
    const each = typed.flatMap(words);
    if (!each.length) return [];
    const whole = each.join('');
    let found = this.ranked((e) => {
      const ranks = each.map((w) => wordRank(e, w));
      const all = ranks.includes(null) ? null : Math.max(...(ranks as number[]));
      const one = wordRank(e, whole);
      return one === null ? all : all === null ? one : Math.min(one, all);
    });
    if (!found.length && forgive)
      found = this.ranked((e) => {
        const single = each.length === 1 ? e.words.map((word) => typos(whole, word)) : [];
        const off = Math.min(typos(whole, e.key), ...single);
        return Number.isFinite(off) ? off : null;
      });
    // A trait's name finds its champions too, after it.
    const trait = found.find(
      (e) => e.kind === 'Trait' && whole.length > 2 && (wordRank(e, whole) ?? 9) <= Rank.Prefix
    );
    if (trait) {
      const members = new Set(this.index.membersOf(trait.term.id).map((u) => u.id));
      const theirs = this.entries.filter((e) => members.has(e.term.id) && !found.includes(e));
      found.push(...theirs.sort((a, b) => b.played - a.played));
    }
    return found.slice(0, HITS).map(({ term, name, kind }) => ({ term, name, kind }));
  }

  private ranked(rank: (e: Entry) => number | null): Entry[] {
    return this.entries
      .flatMap((e) => {
        const r = rank(e);
        return r === null ? [] : [{ e, r }];
      })
      .sort(
        (a, b) =>
          a.r - b.r ||
          ORDER.indexOf(a.e.kind) - ORDER.indexOf(b.e.kind) ||
          b.e.played - a.e.played ||
          a.e.name.localeCompare(b.e.name)
      )
      .map(({ e }) => e);
  }
}

const same = (a: Term, b: Term | undefined) => JSON.stringify(a) === JSON.stringify(b);

function wordRank(e: Entry, w: string): number | null {
  if (e.key === w) return Rank.Exact;
  if (e.nicks.includes(w)) return Rank.Nickname;
  if (e.initials === w) return Rank.Initials;
  if (e.key.startsWith(w)) return Rank.Prefix;
  if (e.words.some((x) => x.startsWith(w))) return Rank.Word;
  if (w.length > 2 && e.key.includes(w)) return Rank.Substring;
  return null;
}

/** How many letters `typed` is off from the start of `name`: added, missed, wrong or swapped.
 * Infinity past what its length allows: one from four letters, two from seven. */
function typos(typed: string, name: string): number {
  const most = typed.length >= 7 ? 2 : typed.length >= 4 ? 1 : 0;
  if (!most || typed[0] !== name[0]) return Infinity;
  let before: number[] = [];
  let last = Array.from({ length: name.length + 1 }, (_, j) => j);
  for (let i = 1; i <= typed.length; i++) {
    const row = [i];
    for (let j = 1; j <= name.length; j++) {
      const same = typed[i - 1] === name[j - 1];
      row[j] = Math.min(last[j] + 1, row[j - 1] + 1, last[j - 1] + (same ? 0 : 1));
      if (i > 1 && j > 1 && typed[i - 1] === name[j - 2] && typed[i - 2] === name[j - 1])
        row[j] = Math.min(row[j], before[j - 2] + 1);
    }
    [before, last] = [last, row];
  }
  const off = Math.min(...last);
  return off <= most ? off : Infinity;
}
