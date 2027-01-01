// `bun test`. The shared shop marks switch.
import { describe, expect, test } from 'bun:test';
import { createMarksSwitch } from './marks';
import { pending, settled } from './testing';

/** A switch whose saves wait until the test settles them, the oldest first. */
function start() {
  const saves: { on: boolean; promise: ReturnType<typeof pending<boolean>> }[] = [];
  const marks = createMarksSwitch((on) => {
    const promise = pending<boolean>();
    saves.push({ on, promise });
    return promise.promise;
  });
  return {
    marks,
    saved: () => {
      const { on, promise } = saves.shift()!;
      promise.resolve(on);
    },
    refused: () => saves.shift()!.promise.reject(new Error('refused')),
  };
}

describe('the marks switch', () => {
  test('flips at once, and a status sent before the flip does not flip it back', async () => {
    const { marks, saved } = start();
    const flip = marks.set(false);
    expect(marks.on.value).toBe(false);
    marks.fromStatus(true);
    expect(marks.on.value).toBe(false);
    saved();
    await flip;
    expect(marks.on.value).toBe(false);
    marks.fromStatus(true);
    expect(marks.on.value).toBe(true);
  });

  test('a refused flip flips back and says why', async () => {
    const { marks, refused } = start();
    const flip = marks.set(false);
    refused();
    await expect(flip).rejects.toThrow('refused');
    expect(marks.on.value).toBe(true);
  });

  test('of two quick flips, only the last is ever shown', async () => {
    const { marks, saved } = start();
    void marks.set(false);
    void marks.set(true);
    saved();
    await settled();
    expect(marks.on.value).toBe(true);
    saved();
    await settled();
    expect(marks.on.value).toBe(true);
  });

  test('two flips refused leave it as it was saved', async () => {
    const { marks, refused } = start();
    const flips = [marks.set(false), marks.set(true)].map((flip) => flip.catch(() => undefined));
    refused();
    refused();
    await Promise.all(flips);
    expect(marks.on.value).toBe(true);
  });
});
