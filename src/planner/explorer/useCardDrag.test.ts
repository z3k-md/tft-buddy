// `bun test`. What a drag along Explorer's chain does, however the chain changes under it.
import { expect, test } from 'bun:test';
import { nextTick, shallowRef } from 'vue';
import { mountSetup, settled } from '../../testing';
import { useFilters } from './filters';
import { index, KAYLE, said, SMEECH, YORICK } from './testing';
import { useCardDrag } from './useCardDrag';

const HEIGHT = 50;
/** The card at this place, each under the last. */
const element = (at: number) =>
  ({
    currentCSSZoom: 1,
    getBoundingClientRect: () => ({ y: at * HEIGHT, height: HEIGHT }),
    setPointerCapture: () => undefined,
  }) as unknown as HTMLElement;

function setup() {
  const { filters, drag } = mountSetup(() => {
    const filters = useFilters(shallowRef(index));
    const elements = () => filters.cards.value.map((_, at) => element(at));
    return { filters, drag: useCardDrag(filters.cards, elements, filters.carry) };
  }).result;
  filters.addUnits([KAYLE, SMEECH, YORICK]);
  /** Presses a card and moves it over another; the answer lets go of it. */
  function pull(from: number, to: number) {
    const event = (at: number) =>
      ({
        button: 0,
        buttons: 1,
        clientY: at * HEIGHT + 1,
        currentTarget: element(from),
      }) as unknown as PointerEvent;
    const { pointerdown, pointermove, pointerup } = drag.presses(from);
    pointerdown(event(from));
    pointermove(event(to));
    return pointerup;
  }
  return { filters, drag, pull, names: () => said(filters.cards.value) };
}

test('a card let go over another takes its place, and that is no click', async () => {
  const { drag, pull, names } = setup();
  const drop = pull(2, 0);
  expect([drag.carried.value?.from, drag.before.value]).toEqual([2, 0]);
  drop();
  await nextTick();
  expect(names()).toEqual(['Yorick 2', 'Kayle 2', 'Smeech 2']);
  expect([drag.carried.value, drag.clicked()]).toEqual([null, false]);
  await settled();
  expect(drag.clicked()).toBe(true);
});

test('a drag is over once the chain changes under it', async () => {
  const { filters, drag, pull, names } = setup();
  const drop = pull(2, 0);
  filters.erase();
  await nextTick();
  expect([drag.carried.value, drag.before.value, drag.clicked()]).toEqual([null, null, true]);
  drop();
  expect(names()).toEqual(['Kayle 2', 'Smeech 2']);
});
