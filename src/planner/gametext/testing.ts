// For tests.
import { STATS, type Span } from './template';

/** Tooltip text as it reads, a stat icon as its label. */
export const plain = (spans: Span[]) =>
  spans
    .map((s) => (s.kind === 'text' ? s.text : s.kind === 'stat' ? `[${STATS[s.stat]}]` : '\n'))
    .join('');
