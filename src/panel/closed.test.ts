// `bun test`. Whether the panel's page knows that its window is hidden.
import { describe, expect, test } from 'bun:test';
import { followClosed } from './closed';

function panel(visible: () => Promise<boolean>) {
  const cbs = { opened: () => {}, closed: () => {} };
  const said: boolean[] = [];
  const bridge = {
    onOpened: async (cb: () => void) => ((cbs.opened = cb), () => {}),
    onClosed: async (cb: () => void) => ((cbs.closed = cb), () => {}),
  };
  const keep = async (s: Promise<() => void>) => void (await s);
  const ready = followClosed(bridge, keep, visible, (closed) => said.push(closed));
  return { cbs, said, ready };
}

describe('followClosed', () => {
  test('a panel made hidden is closed until it opens, and again once it closes', async () => {
    const { cbs, said, ready } = panel(async () => false);
    await ready;
    cbs.opened();
    cbs.closed();
    expect(said).toEqual([true, false, true]);
  });

  test('one that opened before its page listened is open', async () => {
    const { said, ready } = panel(async () => true);
    await ready;
    expect(said).toEqual([false]);
  });

  test('an event is newer than an answer still on its way', async () => {
    let answer = (_: boolean) => {};
    const { cbs, said, ready } = panel(() => new Promise((r) => (answer = r)));
    await new Promise((r) => setTimeout(r));
    cbs.opened();
    answer(false);
    await ready;
    expect(said).toEqual([false]);
  });

  test('a window that will not say counts as open', async () => {
    const { said, ready } = panel(async () => Promise.reject(new Error('no')));
    await ready;
    expect(said).toEqual([false]);
  });
});
