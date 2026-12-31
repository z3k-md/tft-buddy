// Final levels in the search: the ones told apart, and the run of them the player picks.
import type { LevelCell, Levels } from './contract/statsTypes';

/** As the ranked boards' answers have them, in order (crates/link/src/boards/explorer/levels.rs). */
export const LEVELS: readonly (Levels & { label: string })[] = [
  { label: '≤7', from: 0, to: 7 },
  { label: '8', from: 8, to: 8 },
  { label: '9', from: 9, to: 9 },
  { label: '10+', from: 10, to: 255 },
];
const LAST = LEVELS.length - 1;

/** The column a level is in. */
export const columnOf = (level: number) => LEVELS.findIndex((l) => level <= l.to);

/** Whether a column is among the levels picked. */
export const covers = (levels: Levels, at: number) =>
  levels.from <= LEVELS[at].from && LEVELS[at].to <= levels.to;

/** A column clicked: one beside the run joins it, one at its end leaves, and any other starts a new
 * run. Null for none picked, which all of them is too. */
export function toggleLevel(levels: Levels | null, at: number): Levels | null {
  let from = at;
  let to = at;
  if (levels) {
    const first = columnOf(levels.from);
    const last = columnOf(levels.to);
    if (first === at && last === at) return null;
    if (at === first) [from, to] = [first + 1, last];
    else if (at === last) [from, to] = [first, last - 1];
    else if (at === first - 1) to = last;
    else if (at === last + 1) from = first;
  }
  return from === 0 && to === LAST ? null : { from: LEVELS[from].from, to: LEVELS[to].to };
}

/** What the games of `cells`, one for each column, average at the levels picked; null for none. */
export function averageAt(cells: readonly LevelCell[], levels: Levels): number | null {
  const there = cells.filter((c, at) => covers(levels, at) && c.average !== null);
  const boards = there.reduce((sum, c) => sum + c.boards, 0);
  return boards ? there.reduce((sum, c) => sum + c.average! * c.boards, 0) / boards : null;
}

/** "level 8", "level 8 or lower", "level 9 or higher", "levels 8 and 9". */
export function levelsText({ from, to }: Levels): string {
  if (from === 0) return `level ${to} or lower`;
  if (to === LEVELS[LAST].to) return `level ${from} or higher`;
  return from === to ? `level ${from}` : `levels ${from} and ${to}`;
}
