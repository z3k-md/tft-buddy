// Search as the player types (docs/planner.md). Units by name, ignoring case and
// punctuation: exact name, then prefix, then substring, then nicknames ("tf"), then trait names
// ("slayer" lists the Slayers). A digit 1-7 filters by cost, and words combine ("slayer 4").
// A query starting with "@" searches the traits a plan can add one to (an emblem the player
// holds) instead. Runs per keystroke: everything is precomputed per catalog.
import { CatalogIndex, nameKey } from './catalog';
import type { CatalogTrait, CatalogUnit } from './types';

/** How a unit matched, best first. `Any`: only a cost filter, or an empty query. */
export const Rank = { Exact: 0, Prefix: 1, Substring: 2, Nickname: 3, Trait: 4, Any: 5 } as const;
export type Rank = (typeof Rank)[keyof typeof Rank];

/** Short names players type, folded, to the unit name each means. Only names in the catalog apply. */
const NICKNAMES: Readonly<Record<string, string>> = {
  tf: 'Twisted Fate',
  mf: 'Miss Fortune',
  asol: 'Aurelion Sol',
  ww: 'Warwick',
  j4: 'Jarvan IV',
  lb: 'LeBlanc',
  gp: 'Gangplank',
  tk: 'Tahm Kench',
  ks: "K'Sante",
  kda: 'K/DA Akali',
  td: 'True Damage Akali',
  tda: 'True Damage Akali',
  kat: 'Katarina',
  mundo: 'Dr. Mundo',
  nunu: 'Nunu & Willump',
  willump: 'Nunu & Willump',
  renata: 'Renata Glasc',
  kai: "Kai'Sa",
  kaisa: "Kai'Sa",
  lee: 'Lee Sin',
  wu: 'Wukong',
  vlad: 'Vladimir',
  morde: 'Mordekaiser',
  sera: 'Seraphine',
  baron: 'Baron Nashor',
  nash: 'Baron Nashor',
  yi: 'Master Yi',
  xin: 'Xin Zhao',
  cho: "Cho'Gath",
  kog: "Kog'Maw",
  vel: "Vel'Koz",
};

const nicksByName = new Map<string, string[]>();
for (const [nick, name] of Object.entries(NICKNAMES))
  nicksByName.set(name, [...(nicksByName.get(name) ?? []), nick]);

/** The short names players type for a unit, folded. */
export const nicknames = (unitName: string): readonly string[] => nicksByName.get(unitName) ?? [];

interface UnitEntry {
  unit: CatalogUnit;
  /** Folded full name and base name. */
  keys: string[];
  /** Folded words of the names: "Aurelion Sol" → aurelion, sol. */
  words: string[];
  nicks: readonly string[];
  /** Folded names of its traits, and their words. */
  traitKeys: string[];
}

interface TraitEntry {
  trait: CatalogTrait;
  key: string;
  words: string[];
}

export interface UnitHit {
  unit: CatalogUnit;
  rank: Rank;
}

export interface UnitSearch {
  mode: 'units';
  hits: UnitHit[];
  /** Traits the query names (a whole trait name, or every word a trait-name prefix). */
  traits: CatalogTrait[];
  /** The cost filter, if a word was a digit 1-7. */
  cost: number | null;
  /**
   * Set when the best hits are variants of one shop name the query names exactly ("akali"):
   * Enter must not pick one of them implicitly.
   */
  variants: string | null;
}

/** "@": the traits a plan can add one to (an emblem the player holds). */
export interface BonusSearch {
  mode: 'bonus';
  traits: CatalogTrait[];
}

export type SearchResult = UnitSearch | BonusSearch;

/** A name's words, folded. */
export const words = (s: string) =>
  s
    .split(/[\s\-/&]+/)
    .map(nameKey)
    .filter(Boolean);

/** Precomputed search over one catalog. */
export class Searcher {
  private units: UnitEntry[];
  private traits: TraitEntry[];
  /** The traits an emblem grants. */
  private bonus: TraitEntry[];

  constructor(readonly index: CatalogIndex) {
    this.units = index.units.map((unit) => ({
      unit,
      keys: [nameKey(unit.name), nameKey(unit.base_name)],
      words: [...new Set([...words(unit.name), ...words(unit.base_name)])],
      nicks: nicknames(unit.name),
      traitKeys: unit.traits.flatMap((t) => {
        const name = index.trait(t)?.name ?? '';
        return [nameKey(name), ...words(name)];
      }),
    }));
    this.traits = index.traits.map((trait) => ({
      trait,
      key: nameKey(trait.name),
      words: words(trait.name),
    }));
    this.bonus = this.traits.filter((e) => index.hasEmblem(e.trait.id));
  }

  search(query: string): SearchResult {
    const q = query.trimStart();
    if (q.startsWith('@')) return { mode: 'bonus', traits: this.searchBonus(q.slice(1)) };
    return this.searchUnits(q);
  }

  /** How one folded word fits a unit, or null. */
  private wordRank(e: UnitEntry, w: string): Rank | null {
    if (e.keys.includes(w)) return Rank.Exact;
    if (e.keys.some((k) => k.startsWith(w)) || e.words.some((k) => k.startsWith(w)))
      return Rank.Prefix;
    if (e.keys.some((k) => k.includes(w))) return Rank.Substring;
    if (e.nicks.some((n) => n === w || (w.length >= 2 && n.startsWith(w)))) return Rank.Nickname;
    if (e.traitKeys.some((k) => k.startsWith(w))) return Rank.Trait;
    return null;
  }

  /** How a unit fits the words typed, or null: the better of the whole query as one name
   * ("aurelion sol", "kda akali") and every word on its own, ranked by its worst word. */
  private rank(e: UnitEntry, terms: string[], whole: string): Rank | null {
    if (!terms.length) return Rank.Any;
    const name = this.wordRank(e, whole);
    const word = terms
      .map((t) => this.wordRank(e, t))
      .reduce((a, b) => (a === null || b === null ? null : a > b ? a : b));
    if (name === null || word === null) return name ?? word;
    return name < word ? name : word;
  }

  searchUnits(query: string): UnitSearch {
    const parts = query.split(/\s+/).filter(Boolean);
    let cost: number | null = null;
    const terms: string[] = [];
    for (const p of parts) {
      if (/^[1-7]$/.test(p)) cost = Number(p);
      else {
        const k = nameKey(p);
        if (k) terms.push(k);
      }
    }
    const whole = terms.join('');
    const hits: UnitHit[] = [];
    for (const e of this.units) {
      if (cost !== null && e.unit.cost !== cost) continue;
      const rank = this.rank(e, terms, whole);
      if (rank !== null) hits.push({ unit: e.unit, rank });
    }
    hits.sort(
      (a, b) =>
        a.rank - b.rank || a.unit.cost - b.unit.cost || a.unit.name.localeCompare(b.unit.name)
    );

    const traits = terms.length
      ? this.traits
          .filter(
            (t) =>
              t.key === whole ||
              (whole.length >= 2 && t.key.startsWith(whole)) ||
              (terms.length > 1 && terms.every((w) => t.words.some((tw) => tw.startsWith(w))))
          )
          .map((t) => t.trait)
      : [];

    let variants: string | null = null;
    if (hits.length >= 2 && hits[0].rank === Rank.Exact && hits[1].rank === Rank.Exact) {
      const a = hits[0].unit;
      const b = hits[1].unit;
      if (a.base_name === b.base_name && nameKey(a.base_name) === whole) variants = a.base_name;
    }
    return { mode: 'units', hits, traits, cost, variants };
  }

  searchBonus(query: string): CatalogTrait[] {
    const terms = words(query);
    const whole = nameKey(query);
    if (!whole) return [...this.index.emblemTraits];
    const scored: { trait: CatalogTrait; rank: number }[] = [];
    for (const e of this.bonus) {
      let rank: number | null = null;
      if (e.key === whole) rank = 0;
      else if (e.key.startsWith(whole) || e.words.some((w) => w.startsWith(whole))) rank = 1;
      else if (terms.length > 1 && terms.every((t) => e.words.some((w) => w.startsWith(t))))
        rank = 1;
      else if (whole.length >= 2 && initials(e.words) === whole) rank = 1;
      else if (e.key.includes(whole)) rank = 2;
      else if (initials(e.words).startsWith(whole)) rank = 3;
      if (rank !== null) scored.push({ trait: e.trait, rank });
    }
    // The catalog's (name) order inside a rank: the sort is stable.
    scored.sort((a, b) => a.rank - b.rank);
    return scored.map((s) => s.trait);
  }
}

/** "Ionic Spark" → "is", "Infernal Idol" → "ii". */
export function initials(words: string[]): string {
  return words.map((w) => w[0]).join('');
}

/** The pasted text holds a TFT team-planner code (docs/team-codes.md). */
export function looksLikeTeamCode(text: string): boolean {
  return /0[12](?:[0-9a-f]{2,3}){10}(?:TFTSet\d+(?:_\w+)*|None)/i.test(text.replace(/\s+/g, ''));
}
