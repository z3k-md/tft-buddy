// The planner chord recorder's key reading, kept apart from Settings so it can be tested. The
// chords it writes parse as Rust global shortcuts (tauri-plugin-global-shortcut): modifiers
// first, then one key named by its physical code ("Ctrl+Shift+H", "Alt+F2", "Ctrl+Backquote").
import { ref } from 'vue';
import { MAC } from './platform';

/** Settings is recording a chord: Esc cancels the recording, not the drawer (PanelView). */
export const chordRecording = ref(false);

export type KeyPress = Pick<
  KeyboardEvent,
  'code' | 'key' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'
>;

export type Recorded =
  | { kind: 'wait' }
  | { kind: 'cancel' }
  | { kind: 'hint'; hint: string }
  | { kind: 'chord'; chord: string };

const MODIFIER_CODES = /^(Control|Alt|Shift|Meta|OS)(Left|Right)?$/;

/** Codes the shortcut parser takes as they are. Not NumpadEnter or NumpadEqual: the parser
 * reads them as Enter and Equal, so the chord saved would not be the key pressed. */
const NAMED = new Set([
  'Backquote',
  'Backslash',
  'BracketLeft',
  'BracketRight',
  'Comma',
  'Equal',
  'Minus',
  'Period',
  'Quote',
  'Semicolon',
  'Slash',
  'Backspace',
  'Enter',
  'Space',
  'Tab',
  'Delete',
  'End',
  'Home',
  'Insert',
  'PageDown',
  'PageUp',
  'Pause',
  'ArrowDown',
  'ArrowLeft',
  'ArrowRight',
  'ArrowUp',
  'NumpadAdd',
  'NumpadDecimal',
  'NumpadDivide',
  'NumpadMultiply',
  'NumpadSubtract',
]);

/** The key's name in a chord, or null for a key a chord can't use. */
function keyName(code: string): string | null {
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return letter[1];
  const digit = /^Digit([0-9])$/.exec(code);
  if (digit) return digit[1];
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  if (/^Numpad[0-9]$/.test(code)) return code;
  return NAMED.has(code) ? code : null;
}

/** The modifiers a chord can start with, as this keyboard names them. */
export const modifierNames = (mac = MAC) => (mac ? 'Ctrl, Option or Cmd' : 'Ctrl, Alt or Win');

/** What a key press during recording means. */
export function readChord(e: KeyPress): Recorded {
  if (e.code === 'Escape' || e.key === 'Escape') return { kind: 'cancel' };
  if (MODIFIER_CODES.test(e.code)) return { kind: 'wait' };
  const key = keyName(e.code);
  if (!key) return { kind: 'hint', hint: 'That key can’t be part of a chord' };
  if (!e.ctrlKey && !e.altKey && !e.metaKey) {
    return { kind: 'hint', hint: `Hold ${modifierNames()} with the key` };
  }
  const mods = [
    e.ctrlKey && 'Ctrl',
    e.altKey && 'Alt',
    e.shiftKey && 'Shift',
    e.metaKey && 'Super',
  ].filter(Boolean);
  return { kind: 'chord', chord: [...mods, key].join('+') };
}

/** A chord as the player reads it: Win for the Windows key, and a Mac's own names for its keys. */
export function chordLabel(chord: string, mac = MAC): string {
  const names: Record<string, string> = mac ? { Super: 'Cmd', Alt: 'Option' } : { Super: 'Win' };
  return chord
    .split('+')
    .map((part) => names[part] ?? part)
    .join('+');
}
