/** What went wrong, in words. Tauri rejects with the command's error string. */
export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
