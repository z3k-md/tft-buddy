// `bun test`. What's pasted into the search box.
import { expect, test } from 'bun:test';
import { looksLikeTeamCode } from './teamCode';

test('finds a team code in pasted text', () => {
  expect(looksLikeTeamCode('0243f4434383f43fb41e412400407000TFTSet19')).toBe(true);
  expect(looksLikeTeamCode('Team code: 0240f4034213fc3fe4113e93ee3f3449TFTSet19 gl')).toBe(true);
  expect(looksLikeTeamCode('0243a43241440d43f41942d447000000None')).toBe(true);
  expect(looksLikeTeamCode('010102030405060708090ATFTSet13')).toBe(true);
  expect(looksLikeTeamCode('jinx')).toBe(false);
  expect(looksLikeTeamCode('02 TFTSet19')).toBe(false);
});
