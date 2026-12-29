// The planner's keys: what a press does on the screen that's up. PlannerView does it. Enter is for
// that screen: it adds to the board, or to Explorer's terms. Ctrl+Enter is for the other one.
export type View = 'board' | 'comps' | 'explorer';

export type KeyAction =
  /** The press is taken, so the page doesn't act on it either. */
  | 'nothing'
  | 'comps'
  | 'explorer'
  | 'newBoard'
  | 'nextBoard'
  | 'previousBoard'
  | 'saveAs'
  | 'undo'
  | 'up'
  | 'down'
  | 'nextList'
  | 'previousList'
  /** Looks up what's found, or opens the row that's lit. */
  | 'choose'
  /** Everything the text matches, in Explorer. */
  | 'chooseAll'
  /** Puts what's found on the board. */
  | 'add'
  /** As `add`, but the search stays. */
  | 'addMore'
  /** Another breakpoint of the trait in Explorer's bar. */
  | 'shallower'
  | 'deeper'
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
    if (key === 't') return once('newBoard');
    if (key === 'tab') return e.shiftKey ? 'previousBoard' : 'nextBoard';
    if (key === 's') return e.shiftKey ? 'saveAs' : 'nothing';
    if (key === 'z' && at.view === 'board') return 'undo';
  }
  switch (e.key) {
    case 'ArrowUp':
      return 'up';
    case 'ArrowDown':
      return 'down';
    case 'ArrowLeft':
      return at.view === 'explorer' && !at.typed ? 'shallower' : null;
    case 'ArrowRight':
      return at.view === 'explorer' && !at.typed ? 'deeper' : null;
    case 'Tab':
      if (!at.lists) return null;
      return e.shiftKey ? 'previousList' : 'nextList';
    case 'Enter': {
      // Without stats there's nothing to look up.
      const across = (e.ctrlKey || e.metaKey) && at.canExplore;
      const adds = (at.view === 'board') !== across;
      if (adds) return once(e.shiftKey ? 'addMore' : 'add');
      return once(e.shiftKey ? 'chooseAll' : 'choose');
    }
    case 'Backspace':
      // Holding it to clear the search mustn't go on into the board, or Explorer's terms.
      return at.typed || e.repeat || at.view === 'comps' ? null : 'erase';
    case 'Escape':
      return 'back';
    default:
      return null;
  }
}
