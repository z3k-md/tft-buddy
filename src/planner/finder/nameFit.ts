// How well what's typed fits a name: as it is, by what players call it, its initials or a word of
// it, or with a typo or two.

/** What a name goes by, all of it folded (`nameKey`). */
export interface NameKeys {
  key: string;
  words: readonly string[];
  nicks: readonly string[];
  /** "ie"; empty for a single word. */
  initials: string;
}

/** How a word fits, best first. */
const Rank = { Exact: 0, Nickname: 1, Initials: 2, Prefix: 3, Word: 4, Substring: 5 } as const;

/** How one word fits, 0 the best; null when it doesn't. */
export function wordFit(name: NameKeys, w: string): number | null {
  if (name.key === w) return Rank.Exact;
  if (name.nicks.includes(w)) return Rank.Nickname;
  if (name.initials === w) return Rank.Initials;
  if (name.key.startsWith(w)) return Rank.Prefix;
  if (name.words.some((x) => x.startsWith(w))) return Rank.Word;
  if (w.length > 2 && name.key.includes(w)) return Rank.Substring;
  return null;
}

/** Whether `w` is the start of the name, or fits better than that. */
export const isStart = (name: NameKeys, w: string) => (wordFit(name, w) ?? Infinity) <= Rank.Prefix;

/** How several words fit as one name: run together, or each of them, by the worst. */
export function wordsFit(name: NameKeys, typed: readonly string[]): number | null {
  const each = typed.map((w) => wordFit(name, w)).filter((rank) => rank !== null);
  const all = each.length === typed.length && apart(name, typed) ? Math.max(...each) : Infinity;
  const best = Math.min(all, wordFit(name, typed.join('')) ?? Infinity);
  return best === Infinity ? null : best;
}

/** How many letters they are off from the name, or a single one from a word of it; null past what's
 * forgiven. */
export function typoFit(name: NameKeys, typed: readonly string[]): number | null {
  const tried = typed.length === 1 ? [name.key, ...name.words] : [name.key];
  const off = Math.min(...tried.map((of) => typos(typed.join(''), of)));
  return off === Infinity ? null : off;
}

/** Whether each word typed is of a word of the name's own: "ie ie" is two of it, and "viego vi" two
 * champions. */
function apart(name: NameKeys, typed: readonly string[]): boolean {
  const left = [...name.words];
  let short = name.nicks.length > 0 || name.initials.length > 0;
  return [...typed]
    .sort((a, b) => b.length - a.length)
    .every((w) => {
      const starts = left.findIndex((x) => x.startsWith(w));
      const at = starts >= 0 ? starts : left.findIndex((x) => x.includes(w));
      if (at >= 0) left.splice(at, 1);
      else if (short && (name.initials === w || name.nicks.includes(w))) short = false;
      else return false;
      return true;
    });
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
