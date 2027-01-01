// `bun test`. A champion dragged from a list whose row goes before the release: no `pointerup` comes.
import { beforeEach, expect, test } from 'bun:test';
import { mountSetup } from '../../testing';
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

test('the drag ends with the row it began on, and with no other', () => {
  const [kayle, jinx] = [row('kayle'), row('jinx')];
  kayle.result.presses.pointerdown(at(0));
  kayle.result.presses.pointermove(at(50));
  jinx.unmount();
  expect(rosterDrag.ghost.value?.unitId).toBe('kayle');
  kayle.unmount();
  expect(rosterDrag.state.value).toBeNull();
});
