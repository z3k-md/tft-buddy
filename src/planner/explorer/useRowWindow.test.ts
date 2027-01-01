// `bun test`. Which of a long list's rows are laid out.
import { expect, test } from 'bun:test';
import { shallowRef } from 'vue';
import { ROW, useRowWindow } from './useRowWindow';

function setup(count: number) {
  const list = { scrollTop: 0 };
  const rows = shallowRef(Array.from({ length: count }, (_, n) => n));
  const view = useRowWindow(rows, shallowRef(list));
  const at = (row: number) => {
    list.scrollTop = row * ROW;
    view.onScroll();
    return [view.first.value, view.shown.value.length, view.after.value];
  };
  return { list, rows, view, at };
}

test('only the rows in sight are there, with some on either side and room for the rest', () => {
  const { view, at } = setup(200);
  expect(at(0)).toEqual([0, 50, 150]);
  expect(at(19)).toEqual([0, 50, 150]);
  expect(at(20)).toEqual([10, 50, 140]);
  expect(view.shown.value[0]).toBe(10);
  expect(at(190)).toEqual([150, 50, 0]);
});

test('a short list is all there', () => {
  expect(setup(12).at(0)).toEqual([0, 12, 0]);
});

test('a list that gets shorter still fills the window, and a new one starts at its top', () => {
  const { list, rows, view, at } = setup(200);
  at(150);
  rows.value = rows.value.slice(0, 60);
  expect([view.first.value, view.shown.value.length]).toEqual([10, 50]);
  view.toTop();
  expect([list.scrollTop, view.first.value]).toEqual([0, 0]);
});
