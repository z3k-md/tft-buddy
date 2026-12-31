// The JSONL logs the app writes (perf/log.ts and star-log.ts read them).

/** A log's lines, skipping one cut short by a crash. */
export function parseJsonl<T>(text: string): T[] {
  return text.split('\n').flatMap((line) => {
    try {
      return line.trim() ? [JSON.parse(line) as T] : [];
    } catch {
      return [];
    }
  });
}
