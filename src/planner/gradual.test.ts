import { expect, test } from 'bun:test';
import { effectScope, nextTick, ref } from 'vue';
import { firstRows, STEP, useGradual } from './gradual';

const rows = (from: number, n: number) => Array.from({ length: n }, (_, i) => `${from + i}`);

/** A list whose paints happen when the test says. */
function start(first: string[], top = true) {
  const ids = ref(first);
  const paints: (() => void)[] = [];
  const at = { top };
  const scope = effectScope();
  const list = scope.run(() =>
    useGradual(
      () => ids.value,
      () => at.top,
      (then) => paints.push(then)
    )
  )!;
  const paint = () => paints.splice(0).forEach((then) => then());
  return { ids, at, list, paint, paints, scope };
}

test('a long list starts with what shows and grows with each paint until it is whole', () => {
  const { list, paint, paints } = start(rows(0, 2 * STEP + 5));
  const seen = [list.limit.value];
  while (paints.length) {
    paint();
    seen.push(list.limit.value);
  }
  expect(seen).toEqual([STEP, 2 * STEP, Infinity]);
});

test('a short list is built at once', () => {
  expect(start(rows(0, STEP)).list.limit.value).toBe(Infinity);
});

test('a new order or a few new rows leave it whole, and new rows start it over', async () => {
  const { ids, list, paint, paints } = start(rows(0, 30));
  while (paints.length) paint();
  ids.value = [...ids.value].reverse();
  await nextTick();
  expect(list.limit.value).toBe(Infinity);
  ids.value = [...rows(100, 5), ...ids.value];
  await nextTick();
  expect(list.limit.value).toBe(Infinity);
  ids.value = rows(200, 30);
  await nextTick();
  expect(list.limit.value).toBe(STEP);
});

test('a list scrolled down keeps its length', async () => {
  const { ids, at, list, paint, paints } = start(rows(0, 30));
  while (paints.length) paint();
  at.top = false;
  ids.value = rows(200, 30);
  await nextTick();
  expect(list.limit.value).toBe(Infinity);
});

test('finished early, or started over, an old run adds nothing', async () => {
  const { ids, list, paint } = start(rows(0, 60));
  list.finish();
  expect(list.limit.value).toBe(Infinity);
  ids.value = rows(200, 60);
  await nextTick();
  // Two runs wait for this paint, and only the last one's counts.
  paint();
  expect(list.limit.value).toBe(2 * STEP);
});

test('the first rows are taken over the sections in turn', () => {
  const sections = [
    { title: 'a', comps: [1, 2, 3] },
    { title: 'b', comps: [4, 5, 6] },
    { title: 'c', comps: [7] },
  ];
  expect(firstRows(sections, 5)).toEqual([
    { title: 'a', comps: [1, 2, 3] },
    { title: 'b', comps: [4, 5] },
  ]);
  expect(firstRows(sections, 0)).toEqual([]);
  expect(firstRows(sections, Infinity)).toEqual(sections);
});
