/**
 * A value the UI asks for that can also come unasked: only the newest one counts, so an answer
 * asked for before another came is dropped. A failed ask leaves the value as it was.
 */
export function latest<T>(ask: () => Promise<T>, take: (value: T) => void) {
  let newest = 0;
  return {
    async load() {
      const n = ++newest;
      try {
        const value = await ask();
        if (n === newest) take(value);
      } catch {
        // Every screen works without it.
      }
    },
    accept(value: T) {
      newest++;
      take(value);
    },
  };
}
