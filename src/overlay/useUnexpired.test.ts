// `bun test`. Shop marks that are out of date aren't drawn.
import { expect, test } from 'bun:test';
import { nextTick, shallowRef } from 'vue';
import type { SentMarks } from '../contract';
import { mountSetup } from '../testing';
import { useUnexpired } from './useUnexpired';

const sent = (unit_id: string, left: number): SentMarks => ({
  marks: [{ index: 0, unit_id, rect: { x: 0, y: 0, w: 1, h: 1 }, ambiguous: false, flags: [] }],
  expires_ms: Date.now() + left,
});
const after = (ms: number) => new Promise((done) => setTimeout(done, ms));

test('marks go when they expire, and not before when sent again', async () => {
  const marks = shallowRef<SentMarks | null>(sent('jinx', 40));
  const shown = mountSetup(() => useUnexpired(() => marks.value)).result;
  const units = () => shown.value.map((m) => m.unit_id);
  expect(units()).toEqual(['jinx']);
  marks.value = sent('jinx', 300);
  await after(120);
  expect(units()).toEqual(['jinx']);
  marks.value = sent('lux', 40);
  await nextTick();
  expect(units()).toEqual(['lux']);
  await after(120);
  expect(units()).toEqual([]);
});

test('marks that come too late are never drawn', () => {
  expect(mountSetup(() => useUnexpired(() => sent('jinx', -1))).result.value).toEqual([]);
});
