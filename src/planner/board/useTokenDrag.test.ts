// `bun test`. What a drag over the board asks of the plan, however the board changes under it.
import { expect, jest, test } from 'bun:test';
import { ref, shallowRef } from 'vue';
import { mountSetup, settled } from '../../testing';
import { geometry, hexOrigin } from './board';
import type { Hex, PlanEdit, PlanSummon, PlanUnit } from '../../contract';
import { useTokenDrag, type Token } from './useTokenDrag';

const g = geometry(60, 4);
const at = (unit_id: string, row: number, col: number): PlanUnit => ({
  unit_id,
  hex: { row, col },
});
/** An element whose top-left is here. */
const element = (left: number, top: number) =>
  ({
    currentCSSZoom: 1,
    getBoundingClientRect: () => ({ left, top }),
    setPointerCapture: () => undefined,
    style: { removeProperty: () => undefined },
  }) as unknown as HTMLElement;

function setup(...board: PlanUnit[]) {
  const units = shallowRef(board);
  const summons = shallowRef<PlanSummon[]>([]);
  const fixed = ref(false);
  const edits: PlanEdit[] = [];
  const clicks: number[] = [];
  const { result: drag } = mountSetup(() =>
    useTokenDrag({
      board: shallowRef(element(0, 0)),
      geometry: ref(g),
      units,
      summons,
      fixed,
      edit: (change) => edits.push(change),
      click: ({ i }) => clicks.push(i),
    })
  );
  /** Presses a token and moves it to a hex; the answer lets go of it. */
  function pull(token: Token, from: Hex, to: Hex) {
    const [a, b] = [hexOrigin(g, from), hexOrigin(g, to)];
    const event = (x: number, y: number) =>
      ({
        button: 0,
        pointerId: 1,
        clientX: x,
        clientY: y,
        currentTarget: element(a.x, a.y),
      }) as unknown as PointerEvent;
    const { pointerdown, pointermove, pointerup } = drag.presses(token);
    pointerdown(event(a.x, a.y));
    pointermove(event(b.x, b.y));
    return () => pointerup(event(b.x, b.y));
  }
  return { drag, units, summons, fixed, edits, clicks, pull };
}
const jinx: Token = { of: 'unit', i: 0, key: 'jinx#0' };
const [front, back] = [
  { row: 0, col: 0 },
  { row: 3, col: 2 },
];

test('a drop is drawn where it fell until the plan comes back', async () => {
  const { drag, units, edits, pull } = setup(at('jinx', 0, 0));
  const drop = pull(jinx, front, back);
  expect(drag.aim.value).toEqual({ verdict: 'place', target: back });
  expect(drag.hexOf('jinx#0', front)).toEqual(front);
  drop();
  expect(edits).toEqual([{ kind: 'place', index: 0, hex: back }]);
  expect(drag.hexOf('jinx#0', front)).toEqual(back);
  // Refused, it is back where it was.
  units.value = [at('jinx', 0, 0)];
  await settled();
  expect(drag.hexOf('jinx#0', front)).toEqual(front);
});

test('a second drop is drawn for as long as the first was', () => {
  jest.useFakeTimers();
  try {
    const { drag, pull } = setup(at('jinx', 0, 0));
    pull(jinx, front, { row: 1, col: 1 })();
    jest.advanceTimersByTime(400);
    pull(jinx, front, back)();
    jest.advanceTimersByTime(400);
    expect(drag.hexOf('jinx#0', front)).toEqual(back);
    jest.advanceTimersByTime(200);
    expect(drag.hexOf('jinx#0', front)).toEqual(front);
  } finally {
    jest.useRealTimers();
  }
});

test('a unit dropped on another swaps with it, and a summon only moves', () => {
  const { summons, edits, pull } = setup(at('jinx', 0, 0), at('lux', 3, 2));
  pull(jinx, front, back)();
  expect(edits.splice(0)).toEqual([{ kind: 'swap', a: 0, b: 1 }]);
  summons.value = [{ summon_id: 'idol', hex: { row: 1, col: 1 } }];
  const idol: Token = { of: 'summon', i: 0, key: 'idol' };
  pull(idol, { row: 1, col: 1 }, back)();
  expect(edits.splice(0)).toEqual([]);
  pull(idol, { row: 1, col: 1 }, { row: 2, col: 2 })();
  expect(edits).toEqual([{ kind: 'place_summon', index: 0, hex: { row: 2, col: 2 } }]);
});

test('the copy that is dragged is followed as others go, and let go when it does', async () => {
  const { drag, units, edits, pull } = setup(at('lux', 1, 1), at('jinx', 2, 2), at('jinx', 0, 0));
  const second: Token = { of: 'unit', i: 2, key: 'jinx#1' };
  let drop = pull(second, front, back);
  units.value = units.value.slice(1);
  await settled();
  drop();
  expect(edits.splice(0)).toEqual([{ kind: 'place', index: 1, hex: back }]);
  drop = pull({ ...second, i: 1 }, front, back);
  units.value = units.value.slice(0, 1);
  await settled();
  expect(drag.pressed.value).toBe(false);
  drop();
  expect(edits).toEqual([]);
});

test('a swap is with the unit under the pointer, also when one before it goes', async () => {
  const { units, edits, pull } = setup(at('jinx', 0, 0), at('elise', 1, 1), at('lux', 3, 2));
  const drop = pull(jinx, front, back);
  units.value = units.value.filter((u) => u.unit_id !== 'elise');
  await settled();
  drop();
  expect(edits).toEqual([{ kind: 'swap', a: 0, b: 1 }]);
});

test('a press that hardly moves is a click, as is any on a board that is only shown', () => {
  const { fixed, edits, clicks, pull } = setup(at('jinx', 0, 0));
  pull(jinx, front, front)();
  expect(clicks).toEqual([0]);
  fixed.value = true;
  pull(jinx, front, back)();
  expect(clicks).toEqual([0, 0]);
  expect(edits).toEqual([]);
});
