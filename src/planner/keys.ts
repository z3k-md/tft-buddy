// The planner's keys: what a press does. PlannerView does what's the same wherever it's pressed, and
// the screen that's up the rest (screens.ts).
export type SharedKey =
  /** The press is taken, so the page doesn't act on it either. */
  'nothing' | 'newBoard' | 'nextBoard' | 'previousBoard' | 'saveAs' | 'undo';
export type ScreenKey =
  /** Through the matches, then the comps. */
  | 'up'
  | 'down'
  | 'previousTab'
  | 'nextTab'
  /** Opens the comp the keyboard is on, or puts the lit match on the board. */
  | 'enter'
  /** As `enter`, but what's typed stays. */
  | 'enterMore'
  /** Searches for the lit match. */
  | 'filter'
  /** Takes off what was added last: a term, else a champion. */
  | 'erase'
  | 'back';
export type KeyAction = SharedKey | ScreenKey;

export type KeyPress = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'repeat'>;

export interface KeyContext {
  /** There is text in the search box. */
  typed: boolean;
  /** The text matches something; without that Tab moves through the controls. */
  matches: boolean;
}

/** What a press does; null leaves it to the page. */
export function keyAction(e: KeyPress, at: KeyContext): KeyAction | null {
  const once = (action: KeyAction) => (e.repeat ? 'nothing' : action);
  const ctrl = e.ctrlKey || e.metaKey;
  if (ctrl) {
    const key = e.key.toLowerCase();
    if (key === 't') return once('newBoard');
    if (key === 'tab') return e.shiftKey ? 'previousBoard' : 'nextBoard';
    if (key === 's') return e.shiftKey ? 'saveAs' : 'nothing';
    if (key === 'z') return 'undo';
  }
  switch (e.key) {
    case 'ArrowUp':
      return 'up';
    case 'ArrowDown':
      return 'down';
    case 'ArrowLeft':
      return at.typed ? null : 'previousTab';
    case 'ArrowRight':
      return at.typed ? null : 'nextTab';
    case 'Tab':
      return at.matches && !e.shiftKey ? once('filter') : null;
    case 'Enter':
      if (ctrl) return once('filter');
      return once(e.shiftKey ? 'enterMore' : 'enter');
    case 'Backspace':
      // Holding it to clear the search mustn't go on into the terms, or the board.
      return at.typed || e.repeat ? null : 'erase';
    case 'Escape':
      return 'back';
    default:
      return null;
  }
}

/** Whether a press is the page's to act on where the keyboard is, rather than the search box's: Tab
 * moves on from it, unless it takes a match, and on a button Enter and Space press it. */
export function isForPage(e: KeyPress, action: KeyAction | null, onButton: boolean): boolean {
  // Alone, or on the way to a shortcut.
  if (['Shift', 'Control', 'Alt', 'Meta'].includes(e.key)) return true;
  if (e.ctrlKey || e.metaKey) return false;
  if (e.key === 'Tab') return onButton || !action;
  return onButton && (e.key === 'Enter' || e.key === ' ');
}
