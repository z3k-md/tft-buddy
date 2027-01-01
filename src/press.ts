// A press on what can be dragged: let go where it was, it's a click, and moved, it's a drag.

/** Whether a press that has moved this far, in client pixels, is a drag. */
export const isDrag = (dx: number, dy = 0) => Math.hypot(dx, dy) >= 4;

/** Tells the click that the end of a drag makes from the player's own. */
export function dragClicks() {
  let ending = false;
  return {
    /** A drag was let go. */
    dropped() {
      ending = true;
      // The click comes right after, if at all.
      setTimeout(() => (ending = false));
    },
    clicked: () => !ending,
  };
}

type At = Pick<PointerEvent, 'screenX' | 'screenY'>;
type Down = At & Pick<PointerEvent, 'currentTarget' | 'pointerId'>;

export interface Press<T> {
  /** The left button went down on `on`. */
  down(e: Down, on: T): void;
  move(e: At & Pick<PointerEvent, 'buttons'>): void;
  up(): void;
  cancel(): void;
}

/** For a window. `click` is told what the press was on, at its release; `drag` is called as soon as it moves.
 * `ended`, if given, is called when a press stops being a click in the making, whatever became of it. */
export function createPress<T>(
  click: (on: T) => void,
  drag: () => void,
  ended?: () => void
): Press<T> {
  let start: { x: number; y: number; on: T } | null = null;

  function end() {
    const was = start;
    start = null;
    if (was) ended?.();
    return was;
  }

  return {
    down(e, on) {
      // Held, so a quick drag is still heard once the pointer has left the window.
      (e.currentTarget as Element).setPointerCapture(e.pointerId);
      start = { x: e.screenX, y: e.screenY, on };
    },
    move(e) {
      if (!start) return;
      // Released unheard: that press is over, and a later hover mustn't drag.
      if (!(e.buttons & 1)) end();
      else if (isDrag(e.screenX - start.x, e.screenY - start.y)) {
        end();
        drag();
      }
    },
    up() {
      const was = end();
      if (was) click(was.on);
    },
    cancel: () => void end(),
  };
}
