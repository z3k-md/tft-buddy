import { expect, test } from 'bun:test';
import { gather } from './shots';

const after = (ms: number) => new Promise((done) => setTimeout(done, ms));

test('changes close together are told once, and a later one again', async () => {
  let told = 0;
  const changed = gather(() => told++, 10);
  changed();
  changed();
  expect(told).toBe(0);
  await after(30);
  expect(told).toBe(1);
  changed();
  await after(30);
  expect(told).toBe(2);
});
