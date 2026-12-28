// The planner's keys: what a press does on the screen that's up. PlannerView does it.
export type View = 'board' | 'comps' | 'explorer';

export type KeyAction =
  /** The press is taken, so the page doesn't act on it either. */
  | 'nothing'
  | 'comps'
  | 'explorer'
  | 'snapshot'
  | 'saveAs'
  | 'undo'
  | 'up'
  | 'down'
  | 'nextList'
  | 'previousList'
  | 'choose'
  /** As `choose`, but the search stays. */
  | 'chooseMore'
  /** Takes off what was added last. */
  | 'erase'
  | 'back';

export type KeyPress = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'repeat'>;

export interface KeyContext {
  view: View;
  /** There is text in the search box. */
  typed: boolean;
  /** Lists are up for Tab to move between; without them it moves through the controls. */
  lists: boolean;
  /** A stats pack is loaded. */
  canExplore: boolean;
}

/** What a press does; null leaves it to the page. */
export function keyAction(e: KeyPress, at: KeyContext): KeyAction | null {
  const once = (action: KeyAction) => (e.repeat ? 'nothing' : action);
  if (e.ctrlKey || e.metaKey) {
    const key = e.key.toLowerCase();
    if (key === 'k') return once('comps');
    if (key === 'e' && at.canExplore) return once('explorer');
    if (key === 's') return e.shiftKey ? 'saveAs' : once('snapshot');
    if (key === 'z' && at.view === 'board') return 'undo';
  }
  switch (e.key) {
    case 'ArrowUp':
      return 'up';
    case 'ArrowDown':
      return 'down';
    case 'Tab':
      if (!at.lists) return null;
      return e.shiftKey ? 'previousList' : 'nextList';
    case 'Enter':
      return once(e.shiftKey ? 'chooseMore' : 'choose');
    case 'Backspace':
      // Holding it to clear the search mustn't go on into the board, or what Explorer holds.
      return at.typed || e.repeat || at.view === 'comps' ? null : 'erase';
    case 'Escape':
      return 'back';
    default:
      return null;
  }
}
