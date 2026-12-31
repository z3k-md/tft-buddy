// `bun test`. The colours a comp's numbers are in.
import { expect, test } from 'bun:test';
import { grade } from './grade';

test("a comp's numbers are graded around an average player's", () => {
  const avg = [4.2, 4.4, 4.5, 4.6, 5].map((n) => grade('avg_place', n));
  expect(avg).toEqual(['best', 'better', 'par', 'worse', 'worst']);
  expect([0.56, 0.5, 0.44].map((n) => grade('top4_rate', n))).toEqual(['best', 'par', 'worst']);
  expect([0.17, 0.125, 0.09].map((n) => grade('win_rate', n))).toEqual(['best', 'par', 'worst']);
  // Among Challengers, who average 4.2, a 4.4 is a bad comp.
  const challengers = { avg_place: 4.2, top4_rate: 0.56, win_rate: 0.16 };
  expect([4, 4.2, 4.4].map((n) => grade('avg_place', n, challengers))).toEqual([
    'best',
    'par',
    'worst',
  ]);
});
