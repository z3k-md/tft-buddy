// `bun test`. Where a tooltip goes.
import { expect, test } from 'bun:test';
import { placeLabel, placeTip } from './usePlaced';

const room = { w: 1000, h: 700 };
const tip = { w: 200, h: 300 };
const at = (left: number, top: number, of = tip) =>
  placeTip({ left, right: left + 50, top }, of, room);

test('a tooltip opens right of its anchor, on the left once there is no room', () => {
  expect(at(100, 200)).toEqual({ left: 158, top: 196 });
  // It fits up to the gap at the edge.
  expect(at(734, 200).left).toBe(792);
  expect(at(735, 200).left).toBe(527);
});

test('it stays inside the planner', () => {
  expect(at(100, 0).top).toBe(8);
  expect(at(100, 690).top).toBe(392);
  // No room on either side, or in height: its start shows.
  expect(at(400, 300, { w: 990, h: 900 })).toEqual({ left: 8, top: 8 });
});

test("a control's label is centred under it, inside the planner", () => {
  const under = (left: number, top = 20) =>
    placeLabel({ left, right: left + 24, top, bottom: top + 20 }, { w: 160, h: 30 }, room);
  expect(under(300)).toEqual({ left: 232, top: 40 });
  expect(under(10).left).toBe(8);
  expect(under(970).left).toBe(832);
  // At the planner's foot it's over it.
  expect(under(300, 650).top).toBe(670);
  expect(under(300, 651).top).toBe(621);
});
