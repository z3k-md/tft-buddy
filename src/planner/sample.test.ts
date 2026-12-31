// `bun test`. Whose games the stats count, in words.
import { expect, test } from 'bun:test';
import pack from '../../crates/link/tests/fixtures/stats.json';
import type { OverviewPack } from '../contract';
import { lobbyLabel, statsLine } from './sample';

test('whose games are counted reads as a player says it', () => {
  expect(lobbyLabel('na1', 2000, null)).toBe('NA · Emerald+');
  expect(lobbyLabel('euw1', 2800, null)).toBe('EUW · Master+');
  expect(lobbyLabel('NA, KR', 2000, 'challenger')).toBe('NA, KR · Challenger');
  expect(lobbyLabel('KR', 2000, 'master', 'lobby')).toBe('KR · Master+ lobbies');

  const { patch, platform, lobby_floor_score, sampled_boards } = pack;
  const counted = { patch, platform, lobby_floor_score, sampled_boards, rank: null };
  expect(statsLine(counted as OverviewPack, null, 0)).toBe(
    'Patch 19.2 · NA · Emerald+ · 215,224 boards'
  );
});
