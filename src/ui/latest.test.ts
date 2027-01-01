import { expect, test } from 'bun:test';
import { pending, settled } from '../testing';
import { latest } from './latest';

test('it is asked for once its changes are heard, or can’t be', async () => {
  const taken: string[] = [];
  const value = latest(
    async () => 'asked',
    (v) => taken.push(v)
  );
  const listening = pending<() => void>();
  void value.loadAfter(listening.promise);
  await settled();
  expect(taken).toEqual([]);
  listening.resolve(() => undefined);
  await settled();
  expect(taken).toEqual(['asked']);
  await value.loadAfter(Promise.reject('no backend')).catch(() => undefined);
  await settled();
  expect(taken).toEqual(['asked', 'asked']);
});
