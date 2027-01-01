// `bun test`. How the debug panel lists the player's units.
import { expect, test } from 'bun:test';
import setpack from '../../data/setpack.json';
import type { BoardUnit } from '../contract';
import { championName, unitLines } from './units';

test('every champion has a name to show', () => {
  expect(championName('DA_Jinx19')).toBe('Jinx');
  expect(championName('DA_MissFortune19')).toBe('Miss Fortune');
  expect(championName('DA_19_Ahri')).toBe('Ahri');
  expect(championName('DA_AkaliKDA19')).toBe('Akali KDA');
  expect(championName('DA_Akali_TrueDamage19')).toBe('Akali True Damage');
  expect(championName('TFT19_Demonvision_InfernalIdol')).toBe('Infernal Idol');
  for (const { id } of setpack.units) expect(championName(id)).toMatch(/^[A-Z][A-Za-z ]+$/);
});

test('what is not known is a question mark', () => {
  const px = { x: 0, y: 0, w: 1, h: 1 };
  const unit = (over: Partial<BoardUnit>): BoardUnit => ({
    place: 'board',
    spot: 'A4',
    star: 2,
    unit_id: 'DA_Jinx19',
    size: 100,
    bar: px,
    body: px,
    ...over,
  });
  const bench = unit({ place: 'bench', spot: 'bench3', star: null, unit_id: null });
  expect(unitLines([unit({}), bench])).toEqual([
    { spot: 'A4', name: 'Jinx', star: '2★' },
    { spot: 'b3', name: '?', star: '?' },
  ]);
});
