// How the app's numbers read.

/** "unit" for one, "units" for any other number. */
export const plural = (n: number, one: string, many = `${one}s`) => (n === 1 ? one : many);

/** "16,882", or "16.9k" when short. */
export function fmtCount(n: number, short = false): string {
  if (short && n >= 10_000) return `${(n / 1000).toFixed(n >= 100_000 ? 0 : 1)}k`;
  return n.toLocaleString('en-US');
}

/** "1 game", "16,882 games", or "16.9k games" when short. */
export const fmtGames = (n: number, short = false) => `${fmtCount(n, short)} ${plural(n, 'game')}`;

/** "70%", "0.7%" under one, and "<0.1%" for next to none. */
export function fmtShare(share: number): string {
  const percent = share * 100;
  if (percent > 0 && percent < 0.05) return '<0.1%';
  return `${percent < 0.95 ? percent.toFixed(1) : Math.round(percent)}%`;
}

/** An average placement. */
export const fmtAvg = (avg: number) => avg.toFixed(2);

/** A delta is one average less another, both as shown. Below 0 placed better. */
export function less(average: number | null, than: number | null): number | null {
  if (average === null || than === null) return null;
  return Math.round((average - than) * 100) / 100;
}

/** "−0.42", "+0.17": two places, a real minus sign; a dash for one that isn't known. */
export function fmtDelta(d: number | null): string {
  if (d === null) return '–';
  const r = Math.round(d * 100) / 100;
  if (r === 0) return '±0.00';
  return `${r < 0 ? '−' : '+'}${Math.abs(r).toFixed(2)}`;
}
