// Dev builds: tells Rust when the panel's page may look different, so its screenshots
// (src-tauri/src/dev/panel_shots.rs) aren't taken of a page that stands still.
import { invoke } from '@tauri-apps/api/core';

/** How long changes are gathered before they're told, ms. */
const GATHER = 250;

/** What changes the look of a page without touching its elements. */
const EVENTS = [
  'input',
  'load',
  'pointerover',
  'focusin',
  'focusout',
  'scroll',
  'transitionend',
  'animationend',
];

/** Calls `tell` once, `wait` ms after the first of the calls that come in the meantime. */
export function gather(tell: () => void, wait: number): () => void {
  let due = false;
  return () => {
    if (due) return;
    due = true;
    setTimeout(() => {
      due = false;
      tell();
    }, wait);
  };
}

export function tellChanges() {
  const changed = gather(() => void invoke('panel_changed').catch(() => undefined), GATHER);
  new MutationObserver(changed).observe(document, {
    subtree: true,
    childList: true,
    attributes: true,
    characterData: true,
  });
  for (const event of EVENTS)
    document.addEventListener(event, changed, { capture: true, passive: true });
}
