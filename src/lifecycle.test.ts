// `bun test`. A subscription stops exactly once, whether it was set up before or after the
// component unmounted.
import { describe, expect, test } from 'bun:test';
import { useSubscriptions } from './lifecycle';
import { mountSetup } from './testing';

function pending() {
  let resolve!: (stop: () => void) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<() => void>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe('useSubscriptions', () => {
  test('one set up after the unmount stops at once', async () => {
    const { result: keep, unmount } = mountSetup(useSubscriptions);
    const sub = pending();
    let stopped = 0;
    const kept = keep(sub.promise);
    unmount();
    sub.resolve(() => stopped++);
    await kept;
    expect(stopped).toBe(1);
  });

  test('one set up before the unmount stops at the unmount', async () => {
    const { result: keep, unmount } = mountSetup(useSubscriptions);
    let stopped = 0;
    await keep(Promise.resolve(() => stopped++));
    expect(stopped).toBe(0);
    unmount();
    expect(stopped).toBe(1);
  });

  test('one that fails is dropped', async () => {
    const { result: keep, unmount } = mountSetup(useSubscriptions);
    const sub = pending();
    const kept = keep(sub.promise);
    sub.reject(new Error('no backend'));
    await kept;
    unmount();
  });
});
