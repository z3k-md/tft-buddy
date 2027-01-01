// `bun test`. The game's tooltip markup, filled in.
import { expect, test } from 'bun:test';
import { curveAt, formatValue, render } from './template';
import { plain } from './testing';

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

test('<br> ends a line: the one after a live counter stays', () => {
  const t = 'Gain 10.<br>Current: <TFTAttribute attributeID="x"/><br>Each round.';
  expect(plain(render(t))).toBe('Gain 10.\nEach round.');
});

test('text for a live value goes whole, whatever tags are in it', () => {
  const t =
    'Drops Gold!<TFTConditionalStyle attributeId="x" value="0"> (<rules>Total:</> <TFTAttribute attributeID="x"/>)</> Each round.';
  expect(plain(render(t))).toBe('Drops Gold! Each round.');
});
