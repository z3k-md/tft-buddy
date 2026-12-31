// `bun test`. The names players type, and a pasted team code.
import { expect, test } from 'bun:test';
import { initials, looksLikeTeamCode, nicknames, words } from './search';

test('a name goes by its words, its initials and what players call it', () => {
  expect(words("Rabadon's Deathcap")).toEqual(['rabadons', 'deathcap']);
  expect(words('Nunu & Willump')).toEqual(['nunu', 'willump']);
  expect(initials(words('Infinity Edge'))).toBe('ie');
  expect(nicknames('Twisted Fate')).toEqual(['tf']);
  expect(nicknames('True Damage Akali')).toEqual(['td', 'tda']);
  expect(nicknames('Kayle')).toEqual([]);
});

test('finds a team code in pasted text', () => {
  expect(looksLikeTeamCode('0243f4434383f43fb41e412400407000TFTSet19')).toBe(true);
  expect(looksLikeTeamCode('Team code: 0240f4034213fc3fe4113e93ee3f3449TFTSet19 gl')).toBe(true);
  expect(looksLikeTeamCode('0243a43241440d43f41942d447000000None')).toBe(true);
  expect(looksLikeTeamCode('010102030405060708090ATFTSet13')).toBe(true);
  expect(looksLikeTeamCode('jinx')).toBe(false);
  expect(looksLikeTeamCode('02 TFTSet19')).toBe(false);
});
