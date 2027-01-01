// `bun test`. Who gets a press: the planner, or the page where the keyboard is.
import { afterAll, beforeEach, expect, test } from 'bun:test';
import { ref } from 'vue';
import { mountSetup, settled } from '../testing';
import type { KeyAction } from './keys';
import { useKeyboard } from './useKeyboard';

/** As much of an element as is asked for. */
class El {
  constructor(readonly field: boolean) {}
  closest = () => (this.field ? this : null);
  focus = () => void (page.activeElement = this);
}
class Button extends El {}

const page = { activeElement: new El(false) };
const heard = new Set<(e: unknown) => void>();
const stand = {
  HTMLButtonElement: Button,
  document: page,
  window: {
    addEventListener: (_: string, f: () => void) => heard.add(f),
    removeEventListener: (_: string, f: () => void) => heard.delete(f),
  },
};
const real = Object.keys(stand).map((name) => [name, Reflect.get(globalThis, name)] as const);
Object.assign(globalThis, stand);
afterAll(() => {
  for (const [name, value] of real)
    if (value === undefined) Reflect.deleteProperty(globalThis, name);
    else Reflect.set(globalThis, name, value);
});

const input = new El(true);
const done: KeyAction[] = [];
const paused = ref(false);
mountSetup(() =>
  useKeyboard({
    box: ref({ input: input as unknown as HTMLInputElement }),
    paused: () => paused.value,
    search: () => ({ typed: false, matches: false }),
    act: (action) => done.push(action),
  })
);

/** Presses a key with the keyboard on `target`; whether the page is kept from acting on it. */
function press(key: string, target: El, ctrlKey = false) {
  page.activeElement = target;
  let prevented = false;
  const preventDefault = () => (prevented = true);
  const e = {
    key,
    ctrlKey,
    metaKey: false,
    shiftKey: false,
    repeat: false,
    target,
    preventDefault,
  };
  for (const f of heard) f(e);
  return prevented;
}

beforeEach(async () => {
  paused.value = false;
  await settled();
  done.length = 0;
});

test('a key that does something does only that, and the search has the keyboard again', () => {
  expect(press('ArrowDown', new Button(false))).toBe(true);
  expect([done, page.activeElement]).toEqual([['down'], input]);
});

test('a letter is typed in the search, wherever the keyboard was', () => {
  expect(press('a', new Button(false))).toBe(false);
  expect([done, page.activeElement]).toEqual([[], input]);
});

test('on a button, Enter and Space press it and Tab goes on', () => {
  for (const key of ['Enter', ' ', 'Tab']) {
    const button = new Button(false);
    expect(press(key, button)).toBe(false);
    expect([done, page.activeElement]).toEqual([[], button]);
  }
});

test('another field keeps its keys, and so does what is open over the planner', () => {
  const name = new El(true);
  press('t', name, true);
  press('Enter', name);
  expect([done, page.activeElement]).toEqual([[], name]);
  paused.value = true;
  press('Escape', input);
  expect(done).toEqual([]);
});

test('once what was over the planner is gone, the search has the keyboard', async () => {
  paused.value = true;
  await settled();
  page.activeElement = new Button(false);
  paused.value = false;
  await settled();
  expect(page.activeElement).toBe(input);
});
