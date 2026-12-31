// `bun test`. The game's Collab group in the catalog, over the frozen Set 19 set pack and the
// shared status fixtures.
import { describe, expect, test } from 'bun:test';
import pack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import statuses from '../../../crates/planner/tests/fixtures/collab_statuses.json';
import { CatalogIndex } from '../catalog';
import { collabFaces, collabMembers, withCollab } from './collab';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';
import { tallyTraits } from '../tally';
import type { CollabStatus } from '../contract/types';

const catalog = catalogFromSetpack(pack as SetPackJson);
const status = (name: string) =>
  (statuses as { name: string; value: CollabStatus }[]).find((c) => c.name === name)!.value;
const u = (unit_id: string) => ({ unit_id, hex: null });

describe('collabFaces', () => {
  test('a new game says nothing yet', () => {
    expect(collabFaces(status('fresh'))).toBeNull();
  });

  test('a champion in every group left is sure, the others are not', () => {
    const { sure, maybe } = collabFaces(status('narrowing'))!;
    const left = status('narrowing').left.map((g) => status('narrowing').groups[g]);
    expect(sure).toEqual(['DA_Sona19', 'DA_Nasus19']);
    expect(new Set([...sure.slice(1), ...maybe])).toEqual(new Set(left.flat()));
  });

  test('the game told outright: its group, and no doubt', () => {
    const { sure, maybe } = collabFaces(status('told'))!;
    expect(sure).toEqual(['DA_Sona19', ...status('told').groups[7]]);
    expect(maybe).toEqual([]);
  });
});

describe('withCollab', () => {
  test('no group yet: the catalog is unchanged and Collab stays lobby-dependent', () => {
    expect(collabMembers(status('fresh'))).toBeNull();
    expect(withCollab(catalog, status('fresh'))).toBe(catalog);
    expect(withCollab(catalog, null)).toBe(catalog);
  });

  test("the settled group carries Collab: tallies count it and it isn't lobby-dependent", () => {
    const settled = status('settled');
    expect(collabMembers(settled)).toEqual([
      'DA_Sona19',
      'DA_Gnar19',
      'DA_Camille19',
      'DA_Nasus19',
      'DA_Yuumi19',
      'DA_Shyvana19',
    ]);
    const index = new CatalogIndex(withCollab(catalog, settled));
    expect(index.unit('DA_Camille19')!.traits).toContain('DA_Collab19');
    expect(index.unit('DA_Sona19')!.traits.filter((t) => t === 'DA_Collab19')).toHaveLength(1);
    expect(index.unit('DA_Jinx19')!.traits).not.toContain('DA_Collab19');
    expect(index.membersOf('DA_Collab19').map((x) => x.id)).toHaveLength(6);
    const collab = tallyTraits(index, [u('DA_Gnar19'), u('DA_Camille19'), u('DA_Nasus19')]).find(
      (t) => t.trait.id === 'DA_Collab19'
    )!;
    expect(collab.count).toBe(3);
    expect(collab.tier).toBe(1);
    expect(collab.lobby).toBe(false);
  });
});
