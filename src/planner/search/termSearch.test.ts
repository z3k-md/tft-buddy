// `bun test`. What the search makes of what is typed, over the frozen Set 19 set pack.
import { describe, expect, test } from 'bun:test';
import { CatalogIndex } from '../catalog';
import { set19 } from '../mock/set19';
import type { StatsComp, Term } from '../../contract';
import { mergeTerms, termName, termText } from '../rules/terms';
import { TermSearch } from './termSearch';

const index = new CatalogIndex(set19);
const search = new TermSearch(index);

const hits = (text: string, on: Term[] = []) => search.read(text, on).hits.map((h) => h.name);
/** The terms Enter leaves after each of `lines`. */
const terms = (...lines: string[]) =>
  lines.reduce<Term[]>((on, line) => {
    const { done, hits } = search.read(line, on);
    return mergeTerms(
      on,
      [...done, ...hits.slice(0, 1)].flatMap((h) => (h.kind === 'Comp' ? [] : [h.term]))
    );
  }, []);
const line = (...lines: string[]) =>
  terms(...lines)
    .map((t) => termName(index, t))
    .join(' + ');

describe('TermSearch', () => {
  test('names, starts of names, nicknames and initials', () => {
    for (const [typed, name] of [
      ['kayle', 'Kayle'],
      ['infini', 'Infinity Edge'],
      ['ie', 'Infinity Edge'],
      ['bt', 'Bloodthirster'],
      ['gs', 'Giant Slayer'],
      ['shojin', 'Spear of Shojin'],
      ['sword', 'B.F. Sword'],
      ['morde', 'Mordekaiser'],
      ['slayer spat', 'Slayer Emblem'],
    ])
      expect(hits(typed)[0]).toBe(name);
  });

  test('a number beside a champion leaves a trait after it open', () => {
    expect(hits('kayle 3* penta').slice(0, 3)).toEqual([
      '3 Pentakill',
      '5 Pentakill',
      '7 Pentakill',
    ]);
    expect(hits('kayle 3 pentakill')).toEqual(['3 Pentakill']);
  });

  test('a typo or two is forgiven only when nothing fits as typed', () => {
    expect(hits('kalye')[0]).toBe('Kayle');
    expect(hits('mordecaiser')[0]).toBe('Mordekaiser');
    expect(hits('infinty edge')[0]).toBe('Infinity Edge');
    expect(line('kalye infinty edge')).toBe('Kayle + Infinity Edge');
    expect(hits('zzzz')).toEqual([]);
  });

  test('a trait offers each breakpoint, then its emblem and its champions', () => {
    const found = hits('penta');
    expect(found).toHaveLength(5);
    expect(found.slice(0, 4)).toEqual([
      '3 Pentakill',
      '5 Pentakill',
      '7 Pentakill',
      'Pentakill Emblem',
    ]);
    const members = index.membersOf(index.traits.find((t) => t.name === 'Pentakill')!.id);
    expect(found.slice(4).every((name) => members.some((u) => u.name === name))).toBe(true);
  });

  test('"@" finds emblems alone', () => {
    expect(hits('@prod')).toEqual(['Prodigy Emblem']);
    expect(hits('@').every((name) => name.endsWith(' Emblem'))).toBe(true);
    expect(hits('@infinity')).toEqual([]);
  });

  test('a number is a trait’s breakpoint or a champion’s star', () => {
    expect(hits('5 pentakill')[0]).toBe('5 Pentakill');
    expect(hits('pentakill 5')[0]).toBe('5 Pentakill');
    // Six reaches five.
    expect(hits('6 pentakill')[0]).toBe('5 Pentakill');
    expect(terms('kayle 3')).toEqual([{ kind: 'unit', id: 'DA_Kayle19', star: 3, exact: false }]);
  });

  test('a bare number is for the trait typed last, or one of the champions’', () => {
    expect(line('kayle', '5')).toBe('Kayle + 5 Pentakill');
    expect(line('kayle', '3 pentakill', '7')).toBe('Kayle + 7 Pentakill');
    expect(line('5 pentakill', '6 slayer', 'kayle', '2')).toBe('5 Pentakill + 2 Slayer + Kayle');
    expect(hits('5')).toEqual([]);
  });

  test('one line can hold several things', () => {
    expect(line('kayle ie')).toBe('Kayle + Infinity Edge');
    expect(line('kayle infinity edge')).toBe('Kayle + Infinity Edge');
    expect(line('kayle 5 pentakill')).toBe('Kayle + 5 Pentakill');
    expect(line('kayle pentakill 7')).toBe('Kayle + 7 Pentakill');
    expect(line('kayle infinity edge gunb')).toBe('Kayle + Infinity Edge + Hextech Gunblade');
  });

  test('every word of a line is of something', () => {
    const asks = (text: string) => terms(text).map((t) => termText(index, t));
    for (const [typed, ...found] of [
      ['kayle yone 3', 'Kayle', '3★ Yone'],
      ['kayle 3 yone', '3★ Kayle', 'Yone'],
      ['3 kayle 1 yone', '3★ Kayle', '1★+ Yone'],
      ['kayle 3★', '3★ Kayle'],
      ['3* kayle', '3★ Kayle'],
      ['kayle 3star ie', '3★ Kayle', 'Infinity Edge'],
      ['3 star kayle', '3★ Kayle'],
      ['3 star kalye', '3★ Kayle'],
      ['3 star kayle yone', '3★ Kayle', 'Yone'],
      ['yone 2 kayle 3 stars ie', 'Yone', '3★ Kayle', 'Infinity Edge'],
      ['kayle 3 ie yone 3', '3★ Kayle', 'Infinity Edge', '3★ Yone'],
      ['kayle 3 pentakill', 'Kayle', '3 Pentakill'],
      ['7 pentakill 4 slayer', '7 Pentakill', '4 Slayer'],
      ['ie ie', 'Infinity Edge', 'Infinity Edge'],
      ['viego vi 3', 'Viego', '3★ Vi'],
      ['rell morellonomicon', 'Rell', 'Morellonomicon'],
      ['yone ie ie', 'Yone', 'Infinity Edge', 'Infinity Edge'],
      ['elise ionic spark 5', 'Elise', '5 Ionic Spark'],
      ['k/da akali k/da 5', 'K/DA Akali', '5 K/DA'],
      ['kayle 5', 'Kayle', '5 Pentakill'],
      // An item has no number, so this is nothing yet.
      ['zz ie 3'],
      ['ie 3'],
    ])
      expect([typed, ...asks(typed)]).toEqual([typed, ...found]);
  });

  test('a trait no champion brings is on no ranked board', () => {
    expect(hits('superstar')).toEqual([]);
  });

  test('a champion already there is found, and not added twice', () => {
    // Whatever star they're at, it's another that's looked for.
    const kayle = { ...terms('kayle')[0], star: 2, exact: true } as Term;
    expect(hits('ka')).toContain('Kayle');
    expect(hits('ka', [kayle])).not.toContain('Kayle');
    expect(hits('kayle', terms('kayle'))[0]).toBe('Kayle');
    expect(line('kayle', 'kayle')).toBe('Kayle');
  });

  describe('comps', () => {
    const comp = (name: string, carry: string): StatsComp => ({
      key: name,
      name,
      core: [],
      carries: [index.units.find((u) => u.name === carry)!.id],
      trait_ids: [],
      count: 100,
      avg_place: 4,
      top4_rate: 0.5,
      win_rate: 0.1,
      play_rate: 0.1,
      lineups: [{ level: 9, unit_ids: [], count: 100 }],
    });
    const named = new TermSearch(index, new Map(), [
      comp('Jazz Jinx', 'Jinx'),
      comp('Pentakill Mordekaiser · Kayle', 'Mordekaiser'),
      comp('Pentakill Yorick', 'Yorick'),
    ]);
    const first = (text: string) => named.read(text, []).hits[0];

    test('the start of a name finds it, before what its words mean', () => {
      expect(first('jazz ji')).toMatchObject({
        kind: 'Comp',
        key: 'Jazz Jinx',
        name: 'Jazz Jinx',
        carry: { id: 'DA_Jinx19' },
      });
      expect(named.read('jazz jinx', []).hits[1].name).toBe('Jinx');
      expect(first('pentakill mordekaiser k').name).toBe('Pentakill Mordekaiser · Kayle');
    });

    test('a champion, an item or a trait of that name is what it means', () => {
      for (const text of ['jazz', 'jinx', 'pentakill', 'kayle ie'])
        expect(named.read(text, []).hits.some((h) => h.kind === 'Comp')).toBe(false);
    });
  });

  test('of two that fit as well, the more played champion is first', () => {
    const named = index.units.filter((u) => u.name.startsWith('S')).map((u) => u.id);
    const last = named.at(-1)!;
    const found = new TermSearch(index, new Map([[last, 9]])).read('s', []).hits;
    expect(found[0]).toMatchObject({ term: { id: last } });
  });
});
