// `bun test`. A champion dragged from a list: the click its release makes, and a row that goes before
// the release, so that no `pointerup` comes.
import { beforeEach, expect, test } from 'bun:test';
import { mountSetup, settled } from '../../testing';
import { rosterDrag } from './rosterDrag';
import { useUnitDrag } from './useUnitDrag';

beforeEach(() => rosterDrag.cancel());

const row = (unitId: string) =>
  mountSetup(() =>
    useUnitDrag(
      () => unitId,
      () => true,
      () => undefined
    )
  );
const at = (clientX: number) =>
  ({
    button: 0,
    pointerId: 1,
    clientX,
    clientY: 0,
    currentTarget: { currentCSSZoom: 1, setPointerCapture: () => undefined },
  }) as unknown as PointerEvent;

test('the drag ends with the tab it began in, though that is kept', async () => {
  const { result, hide } = row('kayle');
  result.presses.pointerdown(at(0));
  result.presses.pointermove(at(50));
  await hide();
  expect(rosterDrag.ghost.value).toBeNull();
});

test('the drag ends with the row it began on, and with no other', () => {
  const [kayle, jinx] = [row('kayle'), row('jinx')];
  kayle.result.presses.pointerdown(at(0));
  kayle.result.presses.pointermove(at(50));
  jinx.unmount();
  expect(rosterDrag.ghost.value?.unitId).toBe('kayle');
  kayle.unmount();
  expect(rosterDrag.state.value).toBeNull();
});

test("the click a drag ends with isn't one; one after it is, as is a press that stayed put", async () => {
  const { presses, clicked } = row('kayle').result;
  presses.pointerdown(at(0));
  presses.pointerup(at(0));
  expect(clicked()).toBe(true);
  presses.pointerdown(at(0));
  presses.pointermove(at(50));
  presses.pointerup(at(50));
  expect(clicked()).toBe(false);
  await settled();
  expect(clicked()).toBe(true);
});
