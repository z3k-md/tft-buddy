// `bun test`. Settings' status lines, word for word.
import { expect, test } from 'bun:test';
import type { OverviewPack, Sample, StatsStatus, Status } from '../contract';
import { readText, sampleText, statsText, toggleRegion } from './settingsText';

const NOW = 100 * 60_000;
const pack: OverviewPack = {
  set: 19,
  patch: '19.2',
  platform: 'NA1',
  lobby_floor_score: 2000,
  rank: null,
  rank_by: 'player',
  average: null,
  sampled_boards: 1234,
  comps: [],
  items: [],
  preferred: {},
  held_by: {},
  emblems: [],
  explorer_boards: null,
  explorer_status: { kind: 'loading' },
};
const LINE = 'Patch 19.2 · NA · Emerald+ · 1,234 boards · 5 min ago';
const said = (status: StatsStatus, kept: OverviewPack | null) =>
  statsText({ status, pack: kept, fetched_ms: kept && NOW - 5 * 60_000 }, NOW);

test('the stats line says how the pack stands', () => {
  expect(statsText(null, NOW)).toBeNull();
  expect(said({ kind: 'off' }, pack)).toBeNull();
  expect(said({ kind: 'loading' }, null)).toBe('Loading…');
  expect(said({ kind: 'loading' }, pack)).toBe(`${LINE} · checking for newer`);
  expect(said({ kind: 'ready' }, pack)).toBe(LINE);
  expect(said({ kind: 'ready' }, null)).toBeNull();
  const masters = { ...pack, platform: 'NA, KR', rank: 'master' } as const;
  expect(said({ kind: 'ready' }, masters)).toBe(
    'Patch 19.2 · NA, KR · Master+ · 1,234 boards · 5 min ago'
  );
  expect(said({ kind: 'error', message: 'timed out' }, null)).toBe("Couldn't refresh (timed out)");
  expect(said({ kind: 'error', message: 'timed out' }, pack)).toBe(
    "Couldn't refresh (timed out); showing the stats from 5 min ago"
  );
  expect(said({ kind: 'other_set', set: 18 }, null)).toBe('The server only has stats for Set 18');
});

test('regions mix freely, but one always stays', () => {
  const masters = { by: 'player', rank: 'master', regions: ['kr'] } as const satisfies Sample;
  const both = toggleRegion(masters, 'na');
  expect(both).toEqual({ by: 'player', rank: 'master', regions: ['na', 'kr'] });
  expect(toggleRegion(both, 'kr').regions).toEqual(['na']);
  expect(toggleRegion(masters, 'kr')).toEqual(masters);
  expect(sampleText(both)).toBe('Master+ · NA, KR');
  expect(sampleText({ ...masters, by: 'lobby' })).toBe('Master+ lobbies · KR');
});

test('the shop read says what it waits for, then how fast it goes', () => {
  const s: Status = {
    game: {
      pid: 7,
      client: { x: 0, y: 0, width: 3440, height: 1440 },
      foreground: true,
      minimized: false,
    },
    capturing: true,
    read_fps: 11.96,
    read_ms: 7.6,
    notice: null,
    last_error: null,
    hotkey: 'Ctrl+H',
    board_hotkey: 'Ctrl+S',
    shop_marks: true,
    stats_window_available: false,
    hotkey_problem: null,
    board_hotkey_problem: null,
    version: '1.2.3',
    update: null,
  };
  expect(readText(null)).toEqual({ live: false, text: 'Starting…' });
  expect(readText({ ...s, game: null }).text).toBe('TFT isn’t open');
  expect(readText({ ...s, capturing: false })).toEqual({ live: false, text: 'Starting capture…' });
  expect(readText({ ...s, read_fps: 0 })).toEqual({ live: false, text: 'Waiting for a match' });
  expect(readText(s)).toEqual({ live: true, text: '12.0/s · 8 ms' });
  expect(readText({ ...s, read_ms: null }).text).toBe('12.0/s');
});
