// How the stats window shows what the reader knows of a field (`Known`): the value it trusts,
// dimmed while it's held rather than seen, and in red what a read that wasn't trusted saw
// instead. So a dim value alone is covered or off screen, and one with red beside it is there but
// not read. (The window is click-through, so nothing can wait in a tooltip.)
import type { Known } from '../contract';

/** A seen value older than this is held too: its lane is stuck. Lanes read again every 3 s
 * however still the picture. */
export const STALE_MS = 5000;

export interface Shown {
  /** The trusted value, or a dash when there is none. */
  text: string;
  /** Not what the screen shows now. */
  dim: boolean;
  /** What the newest read saw instead, or ''. */
  bad: string;
}

/** Whether the field's value is on screen at `now`, as far as the reader knows. */
export function seen(k: Known<unknown>, now: number): boolean {
  return k.sight === 'seen' && now - k.confirmed_ms <= STALE_MS;
}

export function show<T>(k: Known<T>, now: number, fmt: (v: T) => string = String): Shown {
  const bad =
    k.sight === 'doubted' && k.doubt
      ? `${fmt(k.doubt.value)}?`
      : k.sight === 'unreadable'
        ? k.raw || '?'
        : '';
  const text = k.value === null ? (bad ? '' : '—') : fmt(k.value);
  return { text, dim: !seen(k, now), bad };
}
