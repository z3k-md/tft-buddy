// `bun test`. When the board that's up is asked about, and what stays up meanwhile.
import { expect, test } from 'bun:test';
import { ref, shallowRef } from 'vue';
import breakdowns from '../../../crates/link/tests/fixtures/breakdowns.json';
import { mountSetup, pending, settled } from '../../testing';
import { heldBy, useBreakdown } from './breakdown';
import type { PlanView } from '../planView';
import type { Breakdown, OverviewPack } from '../../contract';

const board = (ids: string, bonus_traits: string[] = []) => {
  const units = [...ids].map((unit_id, col) => ({ unit_id, hex: { row: 0, col } }));
  return {
    units,
    bonus_traits,
    copies: new Map([...ids].map((id) => [id, 1])),
  } as Partial<PlanView> as PlanView;
};

test('a board is asked about from six champions on, and once wherever they stand', async () => {
  const asked: { board: string; answer: ReturnType<typeof pending<Breakdown | null>> }[] = [];
  const plan = shallowRef(board('abcde'));
  const pack = shallowRef<OverviewPack | null>(null);
  const { breakdown } = mountSetup(() =>
    useBreakdown({
      visible: ref(true),
      plan,
      pack,
      bridge: {
        breakdown: (unit_ids, bonus) => {
          asked.push({ board: [...unit_ids, ...bonus].join(''), answer: pending() });
          return asked.at(-1)!.answer.promise;
        },
      },
    })
  ).result;
  const [first] = breakdowns as Breakdown[];
  const put = async (next: PlanView) => {
    plan.value = next;
    await settled();
  };
  await put(board('fedcba'));
  expect(asked).toEqual([]);
  pack.value = { explorer_boards: 'boards' } as OverviewPack;
  await put(board('abcde'));
  expect(asked).toEqual([]);

  await put(board('fedcba'));
  asked[0].answer.resolve(first);
  await settled();
  expect(breakdown.value).toBe(first);
  await put(board('abcdef'));
  expect(asked.map((a) => a.board)).toEqual(['abcdef']);

  // The last one stays until the next is here, and none is there for a board hardly anyone plays.
  await put(board('abcdef', ['!']));
  expect(asked.at(-1)!.board).toBe('abcdef!');
  expect(breakdown.value).toBe(first);
  asked[1].answer.resolve(null);
  await settled();
  expect(breakdown.value).toBeNull();

  await put(board('abcdef'));
  expect(breakdown.value).toBe(first);
  await put(board('abcde'));
  expect(breakdown.value).toBeNull();
});

test("each of a champion's copies holds its own items", () => {
  const breakdown = {
    units: [
      { unit_id: 'a', item_ids: ['emblem'] },
      { unit_id: 'a', item_ids: ['sword'] },
      { unit_id: 'b', item_ids: ['bow'] },
    ],
  } as Partial<Breakdown> as Breakdown;
  const { units } = board('bacaa');
  expect(heldBy(units, breakdown)).toEqual([['bow'], ['emblem'], [], ['sword'], []]);
  expect(heldBy(units, null)).toEqual([[], [], [], [], []]);
});
