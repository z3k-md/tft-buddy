import { expect, test } from 'bun:test';
import { errorText } from './errors';

test("a command's string and an Error read the same however the rest is worded", () => {
  for (const other of [undefined, JSON.stringify]) {
    expect(errorText('no such plan', other)).toBe('no such plan');
    expect(errorText(new TypeError('offline'), other)).toBe('offline');
  }
  expect(errorText({ code: 7 })).toBe('[object Object]');
  expect(errorText({ code: 7 }, JSON.stringify)).toBe('{"code":7}');
});
