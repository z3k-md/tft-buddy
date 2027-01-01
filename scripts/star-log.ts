// Sums up dev builds' star log (src-tauri/src/dev/star_log.rs): what the readers would have ticked off
// by themselves, against what was ticked off by hand.
//
//   bun scripts/star-log.ts [file]     default: star-log.jsonl in data-dir.ts's folder
//
// For each match, every champion's 2★ either has both a sure call and a hand tick (agreed), only a
// tick (missed), or only a call (unchecked). A sure call is suspect, and worth looking into by
// hand, when the champion was bought again after it (fine for a 3★ hunt or a pair, wrong if the
// 2★ was really someone else's) or its tick was taken back.

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

import { DATA_DIR } from './data-dir';
import { parseJsonl } from './jsonl';

/** `start` is an app's, maybe in the middle of a match; older logs call that a match too. */
export type Entry = { t_ms: number } & (
  | { event: 'start' }
  | { event: 'match' }
  | { event: 'buy'; unit_ids: string[] }
  | { event: 'star_up'; verdict: 'sure'; unit_id: string; star: number; marked: boolean }
  | { event: 'star_up'; verdict: 'unclear' }
  | { event: 'tick'; unit_id: string; done: boolean }
);

export interface Summary {
  matches: number;
  buys: number;
  /** Star-ups to 2★ called sure, and star-ups of any level that weren't. */
  sure: number;
  unclear: number;
  agreed: string[];
  missed: string[];
  unchecked: string[];
  suspect: string[];
}

export const parse = parseJsonl<Entry>;

export function summarize(entries: Entry[]): Summary {
  const out: Summary = {
    matches: 0,
    buys: 0,
    sure: 0,
    unclear: 0,
    agreed: [],
    missed: [],
    unchecked: [],
    suspect: [],
  };
  // One match's champions: called 2★ by the readers, ticked by hand, called and then doubtful.
  let called = new Set<string>();
  let ticked = new Set<string>();
  let doubted = new Set<string>();
  let when = 0;
  const close = () => {
    if (!called.size && !ticked.size) return;
    out.matches++;
    const at = new Date(when).toISOString().slice(0, 16).replace('T', ' ');
    const name = (id: string) => `${id} (${at})`;
    for (const id of ticked) (called.has(id) ? out.agreed : out.missed).push(name(id));
    for (const id of called) if (!ticked.has(id)) out.unchecked.push(name(id));
    for (const id of doubted) out.suspect.push(name(id));
  };
  for (const e of entries) {
    if (e.event === 'start' || e.event === 'match') {
      close();
      called = new Set();
      ticked = new Set();
      doubted = new Set();
      when = e.t_ms;
    } else if (e.event === 'buy') {
      out.buys++;
      for (const id of e.unit_ids) if (called.has(id)) doubted.add(id);
    } else if (e.event === 'tick') {
      if (e.done) ticked.add(e.unit_id);
      else if (called.has(e.unit_id)) doubted.add(e.unit_id);
      // Ticked by mistake.
      else ticked.delete(e.unit_id);
    } else if (e.verdict === 'unclear') {
      out.unclear++;
    } else if (e.star === 2) {
      out.sure++;
      called.add(e.unit_id);
    }
  }
  close();
  return out;
}

if (import.meta.main) {
  const file = process.argv[2] ?? join(DATA_DIR, 'star-log.jsonl');
  if (!existsSync(file)) {
    console.error(`No star log at ${file}: play a match with the dev build first.`);
    process.exit(1);
  }
  const s = summarize(parse(readFileSync(file, 'utf8')));
  console.log(`${s.matches} matches, ${s.buys} buys`);
  console.log(`2★ calls: ${s.sure} sure; ${s.unclear} star-ups left unclear`);
  const list = (label: string, names: string[]) => {
    console.log(`${label}: ${names.length}`);
    for (const n of names) console.log(`  ${n}`);
  };
  list('Agreed (called and ticked by hand)', s.agreed);
  list('Missed (ticked by hand, never called)', s.missed);
  list('Unchecked (called, never ticked by hand)', s.unchecked);
  list('Suspect (called, then bought again or unticked)', s.suspect);
}
