// `bun test src`. The game's tooltip templates, filled in over the frozen Set 19 game data (a copy
// of the bundled data/gamedata.json, so a patch refresh changes no test here). One render check
// reads the bundled file itself.
import { describe, expect, test } from 'bun:test';
import bundled from '../../../data/gamedata.json';
import setpack from '../../../data/setpack.json';
import set19 from '../../../crates/planner/tests/fixtures/gamedata.set19.json';
import { GameText, withLiveBreakpoints } from './gamedata';
import { curveAt, formatValue, render, STATS, type Span } from './template';
import type { GameData } from '../../contract';

const text = new GameText(set19 as unknown as GameData);
const plain = (spans: Span[]) =>
  spans
    .map((s) => (s.kind === 'text' ? s.text : s.kind === 'stat' ? `[${STATS[s.stat]}]` : '\n'))
    .join('');

describe('curves and values', () => {
  test('a curve is linear between points and flat past its ends', () => {
    const c: [number, number][] = [
      [0, 0],
      [2, 0.2],
      [3, 0.38],
    ];
    expect(curveAt(c, 1)).toBeCloseTo(0.1);
    expect(curveAt(c, 3)).toBe(0.38);
    expect(curveAt(c, 9)).toBe(0.38);
    expect(curveAt([], 1)).toBeNull();
  });

  test('values print as the game prints them', () => {
    expect(formatValue(0.38, 'percent')).toBe('38%');
    expect(formatValue(0.015, 'percent')).toBe('1.5%');
    expect(formatValue(1.38, 'minus1')).toBe('38%');
    expect(formatValue(0.95, 'inverted')).toBe('5%');
    expect(formatValue(6, 'plain')).toBe('6');
    expect(formatValue(1.256, 'plain')).toBe('1.26');
  });
});

describe('render', () => {
  test('styles nest, close with </> and break lines', () => {
    const spans = render('<Bright>Passive:</> gain <keyword>Captivate</>.<br>Next\r\nline');
    expect(spans[0]).toEqual({ kind: 'text', text: 'Passive:', style: 'bright' });
    expect(spans[2]).toEqual({ kind: 'text', text: 'Captivate', style: 'keyword' });
    expect(plain(spans)).toBe('Passive: gain Captivate.\nNext\nline');
  });

  test('curve values take the tier column, a format and a stat icon', () => {
    const curves = {
      DA: [
        [0, 0],
        [1, 0.08],
        [2, 0.2],
      ] as [number, number][],
    };
    const t = '(4) <TFTCurveTable row="DA" format="percent" column="2" icon="icon.damageamp"/>';
    expect(plain(render(t, { curves }))).toBe('(4) 20%[Amp]');
    expect(plain(render('<TFTCurveTable row="Nope"/>', { curves }))).toBe('?');
  });

  test("live counters and Community Dragon's @variables@", () => {
    const t =
      'Gain @Health@ (@Pct*100@%)<TFTConditionalStyle value="0" activeStyle="hide"> now</>.\r\n<Rules>Current:</> <TFTAttribute style="rules" attributeID="x"/>';
    expect(plain(render(t, { variables: { Health: 100, Pct: 0.25 } }))).toBe('Gain 100 (25%).');
  });
});

describe('the Set 19 game text', () => {
  test("Classical reads as the game's tooltip", () => {
    const tip = text.trait('DA_Virtuosos19')!;
    expect(plain(tip.desc)).toBe(
      'Classical champions Captivate enemies in unique ways. They gain Damage Amp, increased by 1% every 6 seconds an enemy is Captivated.'
    );
    expect(tip.effects.map((e) => e.min)).toEqual([2, 4, 6]);
    expect(plain(tip.effects[0].text)).toBe('(2) 8%[Amp]; the Captivated deal 10% reduced damage.');
    expect(plain(tip.effects[2].text)).toBe(
      '(6) 38%[Amp]; the Captivated have a 15% chance to join your bench on death.'
    );
  });

  test('Frontman fills each tier', () => {
    const tip = text.trait('DA_Frontman19')!;
    expect(plain(tip.desc)).toStartWith('Your team gains 100 Health.');
    expect(plain(tip.effects[1].text)).toBe('(4) 22%[♥], increased to 40%[♥]');
  });

  // Over the bundled file, not the frozen copy: a patch that brings a template the renderer can't
  // fill should fail here.
  test('every bundled trait renders without a missing value', () => {
    const live = new GameText(bundled as unknown as GameData);
    for (const t of (bundled as unknown as GameData).traits) {
      const tip = live.trait(t.id)!;
      const all = [tip.desc, ...tip.effects.map((e) => e.text), tip.post].map(plain).join('\n');
      // A value the renderer can't fill prints as a "?" of its own; one after a word is a question.
      expect({ id: t.id, unfilled: /(?<!\w)\?/.test(all) }).toEqual({ id: t.id, unfilled: false });
    }
  });

  test("a champion's role and unlock", () => {
    expect(text.unit('DA_Vladimir19')).toEqual({
      role: 'Magic Fighter',
      unlock: { level: 8, text: 'Only 1 champion in the 2 front rows of the battlefield.' },
    });
    expect(text.unit('DA_Jhin19')?.unlock).toBeNull();
  });
});

describe('items', () => {
  const live = new GameText(bundled as unknown as GameData);
  const id = (name: string) => setpack.items.find((i) => i.name === name)!.id;
  const tip = (name: string) => live.item(id(name))!;
  const said = (name: string) => tip(name).desc.map(plain);
  const stats = (name: string) => tip(name).stats.map((s) => `${s.value} ${s.stat}`);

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

describe('trait styles', () => {
  test("a tier's style is the game's own", () => {
    // Classical 2/4/6: bronze, silver, gold. Jazz 2/3/4: bronze at 2.
    expect([2, 3, 4, 5, 6, 7].map((n) => text.styleAt('DA_Virtuosos19', n))).toEqual([
      1, 1, 2, 2, 4, 4,
    ]);
    expect(text.styleAt('DA_Jazz19', 2)).toBe(1);
    expect(text.styleAt('DA_Virtuosos19', 1)).toBeNull();
    expect(text.styleAt('Nope', 3)).toBeNull();
  });
});

describe('what the review found', () => {
  const tip = (name: string) =>
    text.trait((set19 as unknown as GameData).traits.find((t) => t.name === name)!.id)!;

  test("per-star values the export resolved keep their star levels (Rell's line damage)", () => {
    expect(plain(tip('Beat Master').desc)).toContain('deals 70%/105%/500% of her total Armor');
  });

  test('a multiplier prints as the percent it adds, and stars as stars (K/DA)', () => {
    const kda = tip('K/DA').effects.map((e) => plain(e.text));
    expect(kda[0]).toStartWith('(3[★]) POP/STARS');
    expect(kda[3]).toBe("(10[★]) I'LL SHOW YOU: Boost all previous effects by 25%.");
  });

  test('a prismatic or other-side version at the same count is conditional', () => {
    const td = tip('True Damage').effects;
    expect(td.filter((e) => e.min === 5).map((e) => e.conditional)).toEqual([
      false,
      true,
      false,
      true,
    ]);
    expect(text.styleAt('DA_Heartsteel19', 7)).toBe(4);
    expect(text.styleAt('DA_Heartsteel19', 9)).toBe(4);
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
});

describe('breakpoints and star counting from the live patch', () => {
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
