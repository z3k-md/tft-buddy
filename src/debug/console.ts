// Dev builds put this in every page: it sends the console's warnings and errors, and what nobody
// caught, to vite.config.ts, which writes them to a file.

function textOf(part: unknown): string {
  if (part instanceof Error) return part.stack || String(part);
  if (typeof part === 'string') return part;
  try {
    return JSON.stringify(part);
  } catch {
    return String(part);
  }
}

function send(level: string, parts: unknown[]) {
  const page = location.pathname + location.search;
  import.meta.hot?.send('buddy:console', { level, page, text: parts.map(textOf).join(' ') });
}

for (const level of ['warn', 'error'] as const) {
  const original = console[level].bind(console);
  console[level] = (...parts) => {
    original(...parts);
    send(level, parts);
  };
}
addEventListener('error', (event) => send('uncaught', [event.error ?? event.message]));
addEventListener('unhandledrejection', (event) => send('unhandled', [event.reason]));
