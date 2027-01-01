// `bun test`. The updates' line in Settings.
import { expect, test } from 'bun:test';
import { ref } from 'vue';
import { mountSetup, settled } from '../testing';
import { useUpdate } from './useUpdate';

function opened(found: string | null) {
  const ready = ref<string | null>(null);
  const commands = { check: async () => found, install: () => Promise.reject('no disk') };
  return { ready, ...mountSetup(() => useUpdate(() => ready.value, commands)).result };
}

test('"Up to date" goes once a later check has downloaded a version', async () => {
  const { ready, outcome, press } = opened(null);
  await press('checking');
  expect(outcome.value).toBe('Up to date');
  ready.value = '0.3.0';
  await settled();
  expect(outcome.value).toBe('');
});

test('a check that finds one is busy until the status names it', async () => {
  const { ready, busy, outcome, press } = opened('0.3.0');
  const pressed = press('checking');
  await settled();
  expect(busy.value).toBe('checking');
  ready.value = '0.3.0';
  await pressed;
  expect([busy.value, outcome.value]).toEqual([null, '']);
});

test('a failed install says why, though its version is no longer ready', async () => {
  const { ready, busy, outcome, press } = opened(null);
  ready.value = '0.3.0';
  await press('installing');
  ready.value = null;
  await settled();
  expect([busy.value, outcome.value]).toEqual([null, 'no disk']);
});
