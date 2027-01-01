// `bun test`. The game's own text, over frozen copies of some of the bundled data/gamedata.json, so a
// patch refresh changes no test of it. Only "every" trait and item read the bundled file itself.
import { describe, expect, test } from 'bun:test';
import bundled from '../../../data/gamedata.json';
import setpack from '../../../data/setpack.json';
import set19 from '../../../crates/planner/tests/fixtures/gamedata.set19.json';
import { GameText, withLiveBreakpoints } from './gamedata';
import items from '../tips/items.set19.json';
import { plain } from './testing';
import type { GameData } from '../../contract';

const text = new GameText(set19 as unknown as GameData);
const live = new GameText(bundled as unknown as GameData);

describe('the Set 19 game text', () => {
  const tip = (name: string) => text.trait(text.data.traits.find((t) => t.name === name)!.id)!;

  test("Classical reads as the game's tooltip", () => {
    const { desc, effects } = tip('Classical');
    expect(plain(desc)).toBe(
      'Classical champions Captivate enemies in unique ways. They gain Damage Amp, increased by 1% every 6 seconds an enemy is Captivated.'
    );
    expect(effects.map((e) => e.min)).toEqual([2, 4, 6]);
    expect(plain(effects[0].text)).toBe('(2) 8%[Amp]; the Captivated deal 10% reduced damage.');
    expect(plain(effects[2].text)).toBe(
      '(6) 38%[Amp]; the Captivated have a 15% chance to join your bench on death.'
    );
  });

  test('Frontman fills each tier', () => {
    const { desc, effects } = tip('Frontman');
    expect(plain(desc)).toStartWith('Your team gains 100 Health.');
    expect(plain(effects[1].text)).toBe('(4) 22%[♥], increased to 40%[♥]');
  });

  // Over the bundled file, not the frozen copy: a patch that brings a template the renderer can't
  // fill should fail here.
  test('every bundled trait renders without a missing value', () => {
    for (const { id } of live.data.traits) {
      const { desc, effects, post } = live.trait(id)!;
      const all = [desc, ...effects.map((e) => e.text), post].map(plain).join('\n');
      // A value the renderer can't fill prints as a "?" of its own; one after a word is a question.
      expect({ id, unfilled: /(?<!\w)\?/.test(all) }).toEqual({ id, unfilled: false });
    }
  });

  test("a champion's role and unlock", () => {
    expect(text.unit('DA_Vladimir19')).toEqual({
      role: 'Magic Fighter',
      unlock: { level: 8, text: 'Only 1 champion in the 2 front rows of the battlefield.' },
    });
    expect(text.unit('DA_Jhin19')?.unlock).toBeNull();
  });

  test("per-star values the export resolved keep their star levels (Rell's line damage)", () => {
    expect(plain(tip('Beat Master').desc)).toContain('deals 70%/105%/500% of her total Armor');
  });

  test('a multiplier prints as the percent it adds, and stars as stars (K/DA)', () => {
    const kda = tip('K/DA').effects.map((e) => plain(e.text));
    expect(kda[0]).toStartWith('(3[★]) POP/STARS');
    expect(kda[3]).toBe("(10[★]) I'LL SHOW YOU: Boost all previous effects by 25%.");
  });

  test('a trait with only a placeholder tier has no tiers (Beach Pop shows its breakpoints)', () => {
    expect(tip('Beach Pop').effects).toEqual([]);
  });

  test('text under the tiers is kept, tag-conditional lines unwrapped', () => {
    expect(plain(tip('Rock').post)).toBe(
      'The Infernal Idol grows stronger based on the star level of your Rock champions.'
    );
    expect(plain(tip('Heartsteel').post)).toContain('Sett: ');
  });

  test('a prismatic or other-side version at the same count is conditional', () => {
    const td = tip('True Damage').effects;
    expect(td.filter((e) => e.min === 5).map((e) => e.conditional)).toEqual([
      false,
      true,
      false,
      true,
    ]);
  });

  test("a tier's style is the game's own", () => {
    // Classical 2/4/6: bronze, silver, gold. Jazz 2/3/4: bronze at 2.
    expect([2, 3, 4, 5, 6, 7].map((n) => text.styleAt('DA_Virtuosos19', n))).toEqual([
      1, 1, 2, 2, 4, 4,
    ]);
    expect(text.styleAt('DA_Jazz19', 2)).toBe(1);
    // Heartsteel: gold at 7, whose prismatic version needs more than the count, and beyond.
    expect(text.styleAt('DA_Heartsteel19', 7)).toBe(4);
    expect(text.styleAt('DA_Heartsteel19', 9)).toBe(4);
    expect(text.styleAt('DA_Virtuosos19', 1)).toBeNull();
    expect(text.styleAt('Nope', 3)).toBeNull();
  });
});

describe('items', () => {
  const frozen = new GameText({ ...set19, items: Object.values(items) } as unknown as GameData);
  const tip = (name: keyof typeof items) => frozen.item(items[name].id)!;
  const said = (name: keyof typeof items) => tip(name).desc.map(plain);
  const stats = (name: keyof typeof items) => tip(name).stats.map((s) => `${s.value} ${s.stat}`);

  test('an item gives its stats, each with its icon', () => {
    expect(stats('Edge of Night')).toEqual(['10% ad', '10% ap', '20 armor', '15% as']);
    expect(stats('Void Gauntlet')).toEqual(['300 health', '10% dura']);
    // One the export works out itself.
    expect(stats('Steadfast Heart')).toEqual(['300 health', '20 armor', '20% critchance']);
    expect(stats('Spatula')).toEqual([]);
  });

  test('what grows with the stage is a range, and what only the game knows is left out', () => {
    expect(said('Lich Bane')).toEqual([
      'The holder’s first attack after each Ability cast deals 175–575 bonus magic damage.',
      'Damage increases based on Stage.',
    ]);
    expect(said("Nashor's Tooth")).toEqual([
      'Attacks grant 2 bonus Mana, increased to 4 if they critically strike.',
    ]);
    expect(said('Aegis of Dawn')[0]).toEndWith("heal some of the holder's Armor.");
    expect(said('Cappa Juice').join()).not.toContain('Current Hats');
    expect(said('Hextech Gunblade')).toEqual([
      'Heal the lowest percent Health ally for 20% of damage dealt.',
    ]);
  });

  test("an item's values are its own, not its radiant's", () => {
    expect(said('Adaptive Helm').join()).toContain('Gain 35 Armor and Magic Resistance.');
    expect(said('Radiant Adaptive Helm').join()).toContain('Gain 85 Armor');
  });

  // Over the bundled file, as for the traits.
  test('every item of the set has text, and no value or tag is left in it', () => {
    for (const item of setpack.items) {
      const { stats, desc } = live.item(item.id)!;
      const all = [...desc.map(plain), ...stats.map((s) => s.value)].join('\n');
      const bad =
        !desc.length || stats.some((s) => !s.value) || /(?<!\w)\?|[<>@{}]|\(\s*\)/.test(all);
      expect({ item: item.name, bad }).toEqual({ item: item.name, bad: false });
    }
  });
});

describe('breakpoints from the live patch', () => {
  test("a trait's breakpoints are its tiers' counts", () => {
    expect(text.breakpoints('DA_KDA19')).toEqual([3, 5, 7, 10, 13, 15, 21]);
    // No tiers in the text: the catalog's stand.
    expect(text.breakpoints('DA_OceanSong19')).toBeNull();
    expect(text.breakpoints('DA_Nothing19')).toBeNull();
  });

  test("the live breakpoints replace the catalog's where the text has them", () => {
    const trait = (id: string, name: string, breakpoints: number[]) => ({
      id,
      name,
      breakpoints,
      unique: false,
      kind: null,
      lobby_dependent: false,
      icon: null,
    });
    const catalog = {
      set: 19,
      version: 'x',
      units: [],
      items: [],
      summons: [],
      traits: [trait('DA_KDA19', 'K/DA', [3, 5]), trait('DA_OceanSong19', 'Beach Pop', [3, 5, 7])],
    };
    const live = withLiveBreakpoints(catalog, text);
    expect(live.traits.map((t) => t.breakpoints)).toEqual([
      [3, 5, 7, 10, 13, 15, 21],
      [3, 5, 7],
    ]);
    expect(withLiveBreakpoints(catalog, null)).toBe(catalog);
  });
});
