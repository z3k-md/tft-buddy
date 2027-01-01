import { expect, test } from 'bun:test';
import { parse, summarize, type Entry } from './star-log';

const at = Date.UTC(2026, 11, 24, 20, 0);
const up = (unit_id: string, star = 2): Entry => ({
  t_ms: at,
  event: 'star_up',
  verdict: 'sure',
  unit_id,
  star,
  marked: true,
});
const tick = (unit_id: string, done = true): Entry => ({ t_ms: at, event: 'tick', unit_id, done });
const buy = (...unit_ids: string[]): Entry => ({ t_ms: at, event: 'buy', unit_ids });
const match: Entry = { t_ms: at, event: 'match' };

test('sorts each match’s champions by who called them', () => {
  const s = summarize([
    match,
    buy('jinx'),
    up('jinx'),
    tick('jinx'),
    tick('lux'),
    up('ashe'),
    buy('ashe'),
    { t_ms: at, event: 'star_up', verdict: 'unclear' },
    // The next match: last match's calls don't carry over. A 3★ isn't a 2★ call.
    match,
    buy('jinx'),
    tick('jinx'),
    up('zed'),
    tick('zed'),
    tick('zed', false),
    up('vi', 3),
    tick('nami'),
    tick('nami', false),
    // Nothing called or ticked: not counted.
    match,
    { t_ms: at, event: 'start' },
  ]);
  const on = (id: string) => `${id} (2026-12-24 20:00)`;
  expect(s).toEqual({
    matches: 2,
    buys: 3,
    sure: 3,
    unclear: 1,
    agreed: [on('jinx'), on('zed')],
    missed: [on('lux'), on('jinx')],
    unchecked: [on('ashe')],
    suspect: [on('ashe'), on('zed')],
  });
});

test('a line cut short is skipped', () => {
  expect(parse(`${JSON.stringify(match)}\n\n{"t_ms": 1, "ev`)).toEqual([match]);
});
