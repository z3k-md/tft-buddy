// `bun test`. When a tooltip opens, moves and closes, on anchors with no page behind them.
import { afterEach, beforeEach, expect, jest, test } from 'bun:test';
import { tips, type TipTarget } from './tips';

/** An anchor at `x`, and what's in it. */
function anchor(x: number, ...inside: Element[]) {
  const el = {
    isConnected: true,
    currentCSSZoom: 1,
    clientWidth: 50,
    scrollWidth: 50,
    getBoundingClientRect: () => new DOMRect(x, 0, 50, 20),
    contains: (other: Element) => other === el || inside.includes(other),
  };
  return el as unknown as HTMLElement & { isConnected: boolean; scrollWidth: number };
}
type Hover = ReturnType<typeof tips.on>;
const at = (el: Element) => ({ currentTarget: el }) as unknown as PointerEvent;
const enter = (on: Hover, el: Element) => on.pointerenter(at(el));
const leave = (on: Hover, el: Element) => on.pointerleave(at(el));

const unit: TipTarget = { kind: 'unit', id: 'kayle' };
const item: TipTarget = { kind: 'item', id: 'ie' };
const onUnit = tips.on(() => unit);
const onItem = tips.on(() => item);
const label = tips.label('Undo');
const says: TipTarget = { kind: 'label', text: 'Undo' };
const open = () => tips.open.value?.target ?? null;

beforeEach(() => {
  globalThis.DOMRect ??= class {
    constructor(
      public x: number,
      public y: number,
      public width: number,
      public height: number
    ) {}
  } as typeof DOMRect;
  jest.useFakeTimers();
});
afterEach(() => {
  tips.close();
  jest.useRealTimers();
});
const wait = (ms: number) => jest.advanceTimersByTime(ms);

test('a tooltip opens after a rest, a label almost at once', () => {
  enter(onUnit, anchor(0));
  wait(299);
  expect(open()).toBeNull();
  wait(1);
  expect(open()).toEqual(unit);
  tips.close();
  enter(label, anchor(0));
  wait(80);
  expect(open()).toEqual(says);
});

test('a pointer passing over opens nothing', () => {
  const a = anchor(0);
  enter(onUnit, a);
  wait(200);
  leave(onUnit, a);
  wait(1000);
  expect(open()).toBeNull();
});

test('an open one moves to the next anchor at once', () => {
  const [a, b] = [anchor(0), anchor(100)];
  enter(onUnit, a);
  wait(300);
  leave(onUnit, a);
  enter(onItem, b);
  expect(tips.open.value).toMatchObject({ target: item, rect: { x: 100 } });
});

test('it stays while the pointer crosses into it, and closes soon after', () => {
  const a = anchor(0);
  enter(onUnit, a);
  wait(300);
  leave(onUnit, a);
  wait(159);
  tips.hold();
  wait(1000);
  expect(open()).toEqual(unit);
  tips.leave();
  wait(159);
  expect(open()).toEqual(unit);
  wait(1);
  expect(open()).toBeNull();
});

test('off an anchor inside another, the outer one is back once the inner can no longer be reached', () => {
  const inner = anchor(10);
  const outer = anchor(0, inner);
  enter(onUnit, outer);
  enter(onItem, inner);
  wait(300);
  expect(open()).toEqual(item);
  leave(onItem, inner);
  wait(159);
  expect(open()).toEqual(item);
  wait(1);
  expect(open()).toEqual(unit);
  leave(onUnit, outer);
  wait(160);
  expect(open()).toBeNull();
});

test('off the inner one before it opened, the outer one waits its own time', () => {
  const inner = anchor(10);
  const outer = anchor(0, inner);
  enter(onUnit, outer);
  enter(label, inner);
  wait(50);
  leave(label, inner);
  wait(299);
  expect(open()).toBeNull();
  wait(1);
  expect(open()).toEqual(unit);
});

test('a press closes it, and it stays closed until the pointer comes again', () => {
  const inner = anchor(10);
  const outer = anchor(0, inner);
  enter(onUnit, outer);
  enter(onItem, inner);
  wait(300);
  tips.close();
  leave(onItem, inner);
  wait(1000);
  expect(open()).toBeNull();
});

test('it goes when its anchor does', () => {
  const a = anchor(0);
  enter(onUnit, a);
  wait(300);
  tips.look();
  expect(open()).toEqual(unit);
  a.isConnected = false;
  tips.look();
  expect(open()).toBeNull();
  // Gone before it could open.
  const b = anchor(0);
  enter(onUnit, b);
  b.isConnected = false;
  wait(300);
  expect(open()).toBeNull();
});

test('with the pointer on the tooltip itself, its anchor can go', () => {
  const a = anchor(0);
  enter(onUnit, a);
  wait(300);
  leave(onUnit, a);
  tips.hold();
  a.isConnected = false;
  tips.look();
  expect(open()).toEqual(unit);
});

test('nothing to say opens nothing', () => {
  enter(
    tips.on(() => null),
    anchor(0)
  );
  enter(tips.label(undefined), anchor(0));
  wait(1000);
  expect(open()).toBeNull();
});

test('a name is only said in full where it is cut off', () => {
  const a = anchor(0);
  enter(tips.whole('Undo'), a);
  wait(1000);
  expect(open()).toBeNull();
  a.scrollWidth = 51;
  enter(tips.whole('Undo'), a);
  wait(80);
  expect(open()).toEqual(says);
});

test('it can open beside something wider than its anchor', () => {
  const [tile, list] = [anchor(40), anchor(0)];
  enter(
    tips.on(
      () => unit,
      () => list
    ),
    tile
  );
  wait(300);
  expect(tips.open.value?.rect.x).toBe(0);
});
