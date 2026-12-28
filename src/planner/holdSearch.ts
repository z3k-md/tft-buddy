// Explorer's search: everything the player can say they have, by name, by what players call it
// ("ie", "bt", "tf") or by a champion's trait, with a typo or two forgiven when nothing fits as
// typed. Precomputed per catalog; runs per keystroke.
import { nameKey, type CatalogIndex } from './catalog';
import { initials, nicknames, words } from './search';

/** Item names players shorten to something other than their initials, or whose initials
 * another shares, folded. */
const ITEM_NICKNAMES: Readonly<Record<string, readonly string[]>> = {
  Bloodthirster: ['bt'],
  Deathblade: ['db'],
  "Dragon's Claw": ['dclaw'],
  'Giant Slayer': ['gs'],
  "Guinsoo's Rageblade": ['grb'],
  'Jeweled Gauntlet': ['jeweled', 'jewelled'],
  Quicksilver: ['qss'],
  "Rabadon's Deathcap": ['dcap', 'rab'],
  'Spear of Shojin': ['sos'],
};

/** Which of two equal matches comes first. */
const KINDS = ['component', 'completed', 'emblem', 'unit', 'radiant', 'artifact', 'special'];

interface Entry {
  id: string;
  name: string;
  kind: number;
  key: string;
  words: string[];
  nicks: readonly string[];
  /** "ie"; empty for a single word. */
  initials: string;
  traits: string[];
}

const Rank = {
  Exact: 0,
  Nickname: 1,
  Initials: 2,
  Prefix: 3,
  Word: 4,
  Substring: 5,
  Trait: 6,
} as const;

export class HoldSearch {
  private entries: Entry[];

  constructor(index: CatalogIndex) {
    const entry = (id: string, name: string, kind: string): Entry => {
      // "Radiant IE": a radiant goes by what its item is called.
      const plain = name.replace(/^Radiant /, '');
      return {
        id,
        name,
        kind: KINDS.indexOf(kind),
        key: nameKey(name),
        words: words(name),
        nicks: kind === 'unit' ? nicknames(name) : (ITEM_NICKNAMES[plain] ?? []),
        initials: words(plain).length > 1 ? initials(words(plain)) : '',
        traits: [],
      };
    };
    this.entries = [
      ...index.catalog.items.map((i) => entry(i.id, i.name, i.kind)),
      ...index.units.map((u) => ({
        ...entry(u.id, u.name, 'unit'),
        traits: u.traits.map((t) => nameKey(index.trait(t)?.name ?? '')).filter(Boolean),
      })),
    ];
  }

  /** The ids found, best first. */
  search(query: string, limit = 12): string[] {
    const typed = words(query);
    if (!typed.length) return [];
    const whole = typed.join('');
    let found = this.ranked((e) => {
      const each = typed.map((w) => wordRank(e, w));
      const all = each.includes(null) ? null : Math.max(...(each as number[]));
      const one = wordRank(e, whole);
      return one === null ? all : all === null ? one : Math.min(one, all);
    });
    if (!found.length)
      found = this.ranked((e) => {
        const off = typed.map((w) => Math.min(...e.words.map((word) => typos(w, word))));
        const least = Math.min(
          off.reduce((a, b) => a + b, 0),
          typos(whole, e.key)
        );
        return Number.isFinite(least) ? least : null;
      });
    return found.slice(0, limit);
  }

  private ranked(rank: (e: Entry) => number | null): string[] {
    return this.entries
      .flatMap((e) => {
        const r = rank(e);
        return r === null ? [] : [{ e, r }];
      })
      .sort((a, b) => a.r - b.r || a.e.kind - b.e.kind || a.e.name.localeCompare(b.e.name))
      .map(({ e }) => e.id);
  }
}

function wordRank(e: Entry, w: string): number | null {
  if (e.key === w) return Rank.Exact;
  if (e.nicks.includes(w)) return Rank.Nickname;
  if (e.initials === w) return Rank.Initials;
  if (e.key.startsWith(w)) return Rank.Prefix;
  if (e.words.some((x) => x.startsWith(w))) return Rank.Word;
  if (w.length > 1 && e.key.includes(w)) return Rank.Substring;
  if (w.length > 1 && e.traits.some((t) => t.startsWith(w))) return Rank.Trait;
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
