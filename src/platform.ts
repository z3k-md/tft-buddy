// Which system the app runs on, for the words that differ: key names, and where the app lives.
export const MAC = typeof navigator !== 'undefined' && /Macintosh/.test(navigator.userAgent);

/** The key the planner's own shortcuts go with. Ctrl works on a Mac too. */
export const CTRL = MAC ? 'Cmd' : 'Ctrl';
