// `bun test`. Search over the frozen Set 19 set pack (all 94 units), a copy of the bundled one.
import { describe, expect, test } from 'bun:test';
import pack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from './catalog';
import { Rank, Searcher, looksLikeTeamCode, type UnitSearch } from './search';
import { catalogFromSetpack, type SetPackJson } from './setpack';

const index = new CatalogIndex(catalogFromSetpack(pack as SetPackJson));
const searcher = new Searcher(index);
const units = (q: string) => searcher.search(q) as UnitSearch;
const names = (q: string) => units(q).hits.map((h) => h.unit.name);
const bonus = (q: string) => {
  const r = searcher.search(q);
  if (r.mode !== 'bonus') throw new Error('expected +1 traits');
  return r.traits.map((t) => t.name);
};

describe('units', () => {
  test('an empty query lists every unit by cost', () => {
    const r = units('');
    expect(r.hits.length).toBe(94);
    expect(r.hits[0].unit.cost).toBe(1);
    expect(r.hits.every((h) => h.rank === Rank.Any)).toBe(true);
  });

  test('ignores case and punctuation', () => {
    expect(names('KSANTE')[0]).toBe("K'Sante");
    expect(names("k'sante")[0]).toBe("K'Sante");
    expect(names('dr mundo')[0]).toBe('Dr. Mundo');
    expect(names('kda akali')[0]).toBe('K/DA Akali');
  });

  test('exact before prefix before substring', () => {
    const r = units('vi');
    expect(r.hits[0].unit.name).toBe('Vi');
    expect(r.hits[0].rank).toBe(Rank.Exact);
    const viego = r.hits.find((h) => h.unit.name === 'Viego');
    expect(viego?.rank).toBe(Rank.Prefix);
    const rank = (n: string) => r.hits.findIndex((h) => h.unit.name === n);
    expect(rank('Viego')).toBeGreaterThan(rank('Vi'));
    const sub = units('ira').hits.map((h) => h.rank);
    expect(sub.every((x) => x === Rank.Substring)).toBe(true);
  });

  test('prefix of any word of the name', () => {
    expect(names('glasc')[0]).toBe('Renata Glasc');
    expect(names('nash')[0]).toBe('Baron Nashor');
    expect(names('will')).toContain('Nunu & Willump');
  });

  test('typing stays in step with the prefix', () => {
    expect(names('jin')[0]).toBe('Jinx');
    expect(names('lu')[0]).toBe('Lucian');
    expect(names('lux')[0]).toBe('Lux');
  });

  test('nicknames', () => {
    expect(names('tf')[0]).toBe('Twisted Fate');
    expect(names('mf')[0]).toBe('Miss Fortune');
    expect(names('tda')[0]).toBe('True Damage Akali');
    expect(units('tf').hits[0].rank).toBe(Rank.Nickname);
  });

  test('nicknames for units outside the set find nothing', () => {
    expect(names('asol')).toEqual([]);
  });

  test('a trait name lists its units', () => {
    const r = units('slayer');
    expect(r.traits.map((t) => t.name)).toEqual(['Slayer']);
    const slayers = index.membersOf(r.traits[0].id).map((u) => u.name);
    expect(r.hits.map((h) => h.unit.name).sort()).toEqual([...slayers].sort());
    expect(r.hits.every((h) => h.rank === Rank.Trait)).toBe(true);
  });

  test('a multi-word trait name', () => {
    const r = units('ionic spark');
    expect(r.traits.map((t) => t.name)).toEqual(['Ionic Spark']);
    expect(r.hits.length).toBe(index.membersOf(r.traits[0].id).length);
  });

  test('several words each have to match, and a unit ranks by its worst one', () => {
    const ranks = (q: string) => units(q).hits.map((h) => [h.unit.name, h.rank]);
    expect(names('jinx zzz')).toEqual([]);
    expect(names('zzz jinx')).toEqual([]);
    expect(ranks('jinx hitmaker')).toEqual([['Jinx', Rank.Trait]]);
    expect(ranks('iss mf')).toEqual([['Miss Fortune', Rank.Nickname]]);
    // Words that make up the name rank as the whole name.
    expect(ranks('twisted fate')).toEqual([['Twisted Fate', Rank.Exact]]);
    expect(ranks('fate twisted')).toEqual([['Twisted Fate', Rank.Prefix]]);
  });

  test('a digit filters by cost, alone or with words', () => {
    expect(units('4').hits.every((h) => h.unit.cost === 4)).toBe(true);
    expect(units('4').cost).toBe(4);
    expect(units('7').hits.map((h) => h.unit.name)).toEqual([
      'Baron Nashor',
      'Rakan',
      'Smeech',
      'Sona',
    ]);
    const r = units('slayer 4');
    expect(r.hits.length).toBeGreaterThan(0);
    expect(r.hits.every((h) => h.unit.cost === 4)).toBe(true);
  });

  test('the two Akalis are separate results, and neither is picked implicitly', () => {
    const r = units('akali');
    expect(r.hits.slice(0, 2).map((h) => h.unit.name)).toEqual(['K/DA Akali', 'True Damage Akali']);
    expect(r.variants).toBe('Akali');
    expect(units('kda').variants).toBeNull();
    expect(units('kda').hits[0].unit.name).toBe('K/DA Akali');
    expect(units('true').hits[0].unit.name).toBe('True Damage Akali');
  });

  test('no match is an empty list', () => {
    expect(names('zzzz')).toEqual([]);
  });
});

describe('+1 traits', () => {
  test('"@" lists the traits an emblem grants', () => {
    const granted = new Set(
      index.catalog.items.filter((i) => i.kind === 'emblem').map((i) => i.grants_trait)
    );
    const all = bonus('@');
    expect(all.length).toBe(granted.size);
    expect(all).toEqual([...all].sort((a, b) => a.localeCompare(b)));
    expect(bonus('@infinity')).toEqual([]);
  });

  test('by name and prefix', () => {
    expect(bonus('@prodigy')[0]).toBe('Prodigy');
    expect(bonus('@prod')[0]).toBe('Prodigy');
    expect(bonus('@front')[0]).toBe('Frontman');
  });
});

describe('team codes', () => {
  test('finds a code in pasted text', () => {
    expect(looksLikeTeamCode('0243f4434383f43fb41e412400407000TFTSet19')).toBe(true);
    expect(looksLikeTeamCode('Team code: 0240f4034213fc3fe4113e93ee3f3449TFTSet19 gl')).toBe(true);
    expect(looksLikeTeamCode('0243a43241440d43f41942d447000000None')).toBe(true);
    expect(looksLikeTeamCode('010102030405060708090ATFTSet13')).toBe(true);
    expect(looksLikeTeamCode('jinx')).toBe(false);
    expect(looksLikeTeamCode('02 TFTSet19')).toBe(false);
  });
});
