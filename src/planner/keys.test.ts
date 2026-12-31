// `bun test`. What each key does.
import { describe, expect, test } from 'bun:test';
import { isForPage, keyAction, type KeyContext, type KeyPress } from './keys';

const idle: KeyContext = { typed: false, matches: false };
const typing: KeyContext = { typed: true, matches: true };

/** "ctrl+shift+s" or "Enter", with `held` for a press that repeats. */
function of(chord: string, held = false): KeyPress {
  const keys = chord.split('+');
  return {
    key: keys.at(-1)!,
    ctrlKey: keys.includes('ctrl'),
    metaKey: keys.includes('cmd'),
    shiftKey: keys.includes('shift'),
    repeat: held,
  };
}
const press = (chord: string, at: KeyContext, held = false) => keyAction(of(chord, held), at);

describe('keyAction', () => {
  test('the shortcuts work with Ctrl or Cmd, typing or not, and with Caps Lock on', () => {
    for (const at of [idle, typing]) {
      expect(press('ctrl+t', at)).toBe('newBoard');
      expect(press('cmd+T', at)).toBe('newBoard');
      expect(press('ctrl+Tab', at)).toBe('nextBoard');
      expect(press('ctrl+shift+Tab', at)).toBe('previousBoard');
      expect(press('ctrl+shift+S', at)).toBe('saveAs');
      expect(press('ctrl+z', at)).toBe('undo');
    }
  });

  test('a held key opens, adds and searches once', () => {
    for (const chord of ['ctrl+t', 'Tab', 'Enter', 'shift+Enter', 'ctrl+Enter'])
      expect(press(chord, typing, true)).toBe('nothing');
    expect(press('ArrowDown', typing, true)).toBe('down');
  });

  test('Enter is for the board, Tab and Ctrl+Enter for the search', () => {
    expect(press('Enter', typing)).toBe('enter');
    expect(press('shift+Enter', typing)).toBe('enterMore');
    expect(press('ctrl+Enter', typing)).toBe('filter');
    expect(press('Tab', typing)).toBe('filter');
    // With nothing to search for, it moves through the controls.
    expect(press('Tab', idle)).toBeNull();
    expect(press('shift+Tab', typing)).toBeNull();
  });

  test('←/→ go through the tabs, and through the text while there is some', () => {
    expect(press('ArrowLeft', idle)).toBe('previousTab');
    expect(press('ArrowRight', idle)).toBe('nextTab');
    expect(press('ArrowRight', typing)).toBeNull();
  });

  test('Backspace clears the text before it takes anything off, and never by being held', () => {
    expect(press('Backspace', idle)).toBe('erase');
    expect(press('Backspace', idle, true)).toBeNull();
    expect(press('Backspace', typing)).toBeNull();
  });

  test('typing is left to the search box', () => {
    expect(press('k', idle)).toBeNull();
    expect(press('ctrl+a', typing)).toBeNull();
  });
});

test('Tab goes through the controls, and one it is on is pressed', () => {
  const forPage = (chord: string, at: KeyContext, onButton: boolean) =>
    isForPage(of(chord), press(chord, at), onButton);
  // A match is taken from the search box alone.
  expect([forPage('Tab', idle, false), forPage('Tab', typing, false)]).toEqual([true, false]);
  expect(forPage('Tab', typing, true)).toBe(true);
  expect(forPage('shift+Tab', typing, false)).toBe(true);
  expect(forPage('ctrl+Tab', idle, true)).toBe(false);
  for (const key of ['Enter', ' '])
    expect([forPage(key, idle, true), forPage(key, idle, false)]).toEqual([true, false]);
  // The rest is typed into the search, wherever the keyboard is.
  expect(forPage('k', idle, true)).toBe(false);
  expect(forPage('Escape', idle, true)).toBe(false);
});
