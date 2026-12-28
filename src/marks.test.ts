// `bun test`. The shared shop marks switch.
import { describe, expect, test } from 'bun:test';
import { createMarksSwitch } from './marks';

/** A save that waits until the test settles it. */
function pendingSave() {
  let settle: (ok: boolean) => void = () => undefined;
  const save = (on: boolean) =>
    new Promise<boolean>((resolve, reject) => {
      settle = (ok) => (ok ? resolve(on) : reject(new Error('refused')));
    });
  return { save, settle: (ok: boolean) => settle(ok) };
}

describe('the marks switch', () => {
  test('follows the status', () => {
    const marks = createMarksSwitch(async (on) => on);
    marks.fromStatus(false);
    expect(marks.on.value).toBe(false);
    marks.fromStatus(true);
    expect(marks.on.value).toBe(true);
  });

  test('flips at once, before the save is done', async () => {
    const { save, settle } = pendingSave();
    const marks = createMarksSwitch(save);
    const flip = marks.set(false);
    expect(marks.on.value).toBe(false);
    settle(true);
    await flip;
    expect(marks.on.value).toBe(false);
  });

  test('a status sent before the flip does not flip it back', async () => {
    const { save, settle } = pendingSave();
    const marks = createMarksSwitch(save);
    const flip = marks.set(false);
    marks.fromStatus(true);
    expect(marks.on.value).toBe(false);
    settle(true);
    await flip;
    expect(marks.on.value).toBe(false);
    marks.fromStatus(true);
    expect(marks.on.value).toBe(true);
  });

  test('a refused flip flips back and says why', async () => {
    const { save, settle } = pendingSave();
    const marks = createMarksSwitch(save);
    const flip = marks.set(false);
    settle(false);
    await expect(flip).rejects.toThrow('refused');
    expect(marks.on.value).toBe(true);
  });
});
