// What the planner says in words.
import type { ExportRefusal, ImportReport, SnapshotOutcome } from './contract/types';

/** "unit" for one, "units" for any other number. */
export const plural = (n: number, one: string, many = `${one}s`) => (n === 1 ? one : many);

/** What a copied game board says: what came over, and what didn't. */
export function snapshotText(out: Omit<SnapshotOutcome, 'state'>): string {
  const from = out.round ? ` from ${out.round}` : '';
  const parts = [`Copied ${out.added} ${plural(out.added, 'unit')}${from}`];
  if (out.unread) parts.push(`${out.unread} couldn’t be read`);
  if (out.extra) parts.push(`${out.extra} extra ${plural(out.extra, 'copy', 'copies')} left out`);
  // A unit that couldn't be read hides the emblems too, and is said already.
  if (!out.emblems_read && !out.unread) parts.push('emblems couldn’t be read');
  if (out.changing) parts.push('board was still changing');
  return parts.join(' · ');
}

/** What an imported team code brought. */
export function importText(r: ImportReport): string {
  const parts = [`Imported ${r.added.length} ${plural(r.added.length, 'unit')}`];
  if (r.unknown_ids.length) parts.push(`${r.unknown_ids.length} unknown skipped`);
  if (r.set === 'None') parts.push('PBE code');
  return parts.join(' · ');
}

/** Why a plan has no team code; `missing` names the units without an id in one. */
export function refusedText(reason: ExportRefusal, missing: readonly string[]): string {
  return {
    empty: 'Add units to get a team code',
    too_many: 'A team code holds 10 different units',
    no_id: `No team-code id for ${missing.join(', ')}`,
  }[reason];
}
