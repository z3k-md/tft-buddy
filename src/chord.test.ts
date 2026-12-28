// `bun test`. The chord recorder's key reading.
import { describe, expect, test } from 'bun:test';
import chords from '../src-tauri/tests/fixtures/chords.json';
import { chordLabel, readChord, type KeyPress } from './chord';

const press = (code: string, mods: Partial<KeyPress> = {}): KeyPress => ({
  code,
  key: '',
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

describe('readChord', () => {
  test('a modifier with a key is a chord, modifiers first', () => {
    expect(readChord(press('KeyH', { ctrlKey: true }))).toEqual({ kind: 'chord', chord: 'Ctrl+H' });
    expect(readChord(press('KeyP', { altKey: true, shiftKey: true }))).toEqual({
      kind: 'chord',
      chord: 'Alt+Shift+P',
    });
    expect(readChord(press('Digit2', { ctrlKey: true, metaKey: true }))).toEqual({
      kind: 'chord',
      chord: 'Ctrl+Super+2',
    });
    expect(readChord(press('F5', { altKey: true }))).toEqual({ kind: 'chord', chord: 'Alt+F5' });
    expect(readChord(press('Backquote', { ctrlKey: true }))).toEqual({
      kind: 'chord',
      chord: 'Ctrl+Backquote',
    });
  });

  test('modifiers alone wait for the key', () => {
    expect(readChord(press('ControlLeft', { ctrlKey: true })).kind).toBe('wait');
    expect(readChord(press('ShiftRight', { shiftKey: true, altKey: true })).kind).toBe('wait');
    expect(readChord(press('MetaLeft', { metaKey: true })).kind).toBe('wait');
  });

  test('Esc cancels, even with a modifier held', () => {
    expect(readChord(press('Escape')).kind).toBe('cancel');
    expect(readChord(press('Escape', { ctrlKey: true })).kind).toBe('cancel');
  });

  test('a bare key or Shift alone needs Ctrl, Alt or Win', () => {
    expect(readChord(press('KeyH')).kind).toBe('hint');
    expect(readChord(press('KeyH', { shiftKey: true })).kind).toBe('hint');
  });

  test('keys a shortcut can’t name are refused', () => {
    expect(readChord(press('IntlBackslash', { ctrlKey: true })).kind).toBe('hint');
    expect(readChord(press('ContextMenu', { altKey: true })).kind).toBe('hint');
  });
});

// settings.rs reads the same file: Rust's shortcut parser must take every chord in it as the key
// pressed.
test('every key records the chord Rust is shown to take, or none', () => {
  const held = { ctrlKey: true, altKey: true, shiftKey: true, metaKey: true };
  for (const [code, chord] of Object.entries(chords)) {
    const read = readChord(press(code, held));
    expect([code, read.kind === 'chord' ? read.chord : null]).toEqual([code, chord]);
  }
});

test('chordLabel names the keys as the keyboard does', () => {
  expect(chordLabel('Ctrl+Super+H', false)).toBe('Ctrl+Win+H');
  expect(chordLabel('Alt+H', false)).toBe('Alt+H');
  expect(chordLabel('Alt+Super+H', true)).toBe('Option+Cmd+H');
  expect(chordLabel('Ctrl+H', true)).toBe('Ctrl+H');
});
