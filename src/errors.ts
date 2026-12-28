// A caught error in words. On its own, so code that runs without a window (the tests) can use it:
// api.ts reads `window` as it loads.

/** What went wrong. Tauri rejects with the command's error string; `other` words anything that is
 * neither that nor an Error. */
export function errorText(e: unknown, other: (e: unknown) => string = String): string {
  return typeof e === 'string' ? e : e instanceof Error ? e.message : other(e);
}
