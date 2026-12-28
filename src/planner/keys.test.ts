// `bun test`. What each key does on each screen.
import { describe, expect, test } from 'bun:test';
import { keyAction, type KeyContext, type KeyPress } from './keys';

const board: KeyContext = { view: 'board', typed: false, lists: false, canExplore: true };
const searching: KeyContext = { ...board, typed: true, lists: true };
const comps: KeyContext = { ...board, view: 'comps', lists: true };
const explorer: KeyContext = { ...board, view: 'explorer', lists: true };

/** "ctrl+shift+s" or "Enter", with `held` for a press that repeats. */
function press(chord: string, at: KeyContext, held = false) {
  const keys = chord.split('+');
  const e: KeyPress = {
    key: keys.at(-1)!,
    ctrlKey: keys.includes('ctrl'),
    metaKey: keys.includes('cmd'),
    shiftKey: keys.includes('shift'),
    repeat: held,
  };
  return keyAction(e, at);
}

describe('keyAction', () => {
  test('the shortcuts work on every screen, with Ctrl or Cmd, and with Caps Lock on', () => {
    for (const at of [board, searching, comps, explorer]) {
      expect(press('ctrl+k', at)).toBe('comps');
      expect(press('cmd+K', at)).toBe('comps');
      expect(press('ctrl+e', at)).toBe('explorer');
      expect(press('ctrl+shift+S', at)).toBe('saveAs');
    }
  });

  test('a held key opens and adds once', () => {
    for (const chord of ['ctrl+k', 'ctrl+e', 'Enter', 'shift+Enter', 'ctrl+Enter'])
      expect(press(chord, searching, true)).toBe('nothing');
    expect(press('ArrowDown', searching, true)).toBe('down');
  });

  test('Enter is for the screen that is up, and Ctrl+Enter for the other', () => {
    for (const at of [board, searching]) {
      expect(press('Enter', at)).toBe('add');
      expect(press('shift+Enter', at)).toBe('addMore');
      expect(press('ctrl+Enter', at)).toBe('choose');
      expect(press('cmd+Enter', at)).toBe('choose');
      expect(press('ctrl+shift+Enter', at)).toBe('chooseAll');
    }
    expect(press('Enter', explorer)).toBe('choose');
    expect(press('shift+Enter', explorer)).toBe('chooseAll');
    expect(press('ctrl+Enter', explorer)).toBe('add');
    expect(press('Enter', comps)).toBe('choose');
  });

  test('without ranked boards there is no Explorer to open, and every Enter adds', () => {
    const offline = { ...searching, canExplore: false };
    expect(press('ctrl+e', offline)).toBeNull();
    expect(press('Enter', offline)).toBe('add');
    expect(press('ctrl+Enter', offline)).toBe('add');
    expect(press('shift+Enter', offline)).toBe('addMore');
  });

  test('←/→ go through the breakpoints in Explorer, and through the text while there is some', () => {
    expect(press('ArrowLeft', explorer)).toBe('shallower');
    expect(press('ArrowRight', explorer)).toBe('deeper');
    expect(press('ArrowRight', { ...explorer, typed: true })).toBeNull();
    expect(press('ArrowRight', board)).toBeNull();
  });

  test('undo is the board’s: elsewhere Ctrl+Z is the search box’s own', () => {
    expect(press('ctrl+z', board)).toBe('undo');
    expect(press('ctrl+z', comps)).toBeNull();
    expect(press('ctrl+z', explorer)).toBeNull();
  });

  test('Backspace clears the search before it takes anything off, and never by being held', () => {
    expect(press('Backspace', board)).toBe('erase');
    expect(press('Backspace', explorer)).toBe('erase');
    expect(press('Backspace', searching)).toBeNull();
    expect(press('Backspace', board, true)).toBeNull();
    expect(press('Backspace', comps)).toBeNull();
  });

  test('Tab moves between lists, and through the controls when there are none', () => {
    expect(press('Tab', searching)).toBe('nextList');
    expect(press('shift+Tab', searching)).toBe('previousList');
    expect(press('Tab', board)).toBeNull();
  });

  test('typing is left to the search box', () => {
    expect(press('k', board)).toBeNull();
    expect(press('ctrl+a', board)).toBeNull();
  });
});
