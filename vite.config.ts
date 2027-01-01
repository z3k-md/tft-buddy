import { defineConfig, type Plugin } from 'vite';
import vue from '@vitejs/plugin-vue';
import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { buildPlanner } from './scripts/wasm.ts';

// TFT Buddy's own port, so it can run next to other Tauri apps' dev servers on 1420.
const PORT = 1430;

// Dev builds write each window's console warnings, errors and uncaught exceptions to
// logs/frontend.log, so a broken page can be read without opening devtools.
const CONSOLE_LOG = 'logs/frontend.log';

function consoleToFile(): Plugin {
  return {
    name: 'buddy-console-to-file',
    apply: 'serve',
    transformIndexHtml: () => [
      {
        tag: 'script',
        attrs: { type: 'module', src: '/src/debug/console.ts' },
        injectTo: 'head-prepend',
      },
    ],
    configureServer(server) {
      mkdirSync('logs', { recursive: true });
      writeFileSync(CONSOLE_LOG, '');
      server.ws.on('buddy:console', (data: { level: string; page: string; text: string }) => {
        const time = new Date().toTimeString().slice(0, 8);
        appendFileSync(CONSOLE_LOG, `${time} ${data.level} ${data.page}\n${data.text}\n\n`);
      });
    },
  };
}

/** Brings the browser harness's planner up to date as a page loads it. */
function plannerWasm(): Plugin {
  return {
    name: 'buddy-planner-wasm',
    configureServer(server) {
      server.middlewares.use((request, _, next) => {
        if (request.url?.endsWith('.wasm')) buildPlanner().then(() => next(), next);
        else next();
      });
    },
  };
}

export default defineConfig({
  plugins: [vue(), consoleToFile(), plannerWasm()],

  // `bun run vite` runs Vite under Node when Node is on PATH and under Bun when it isn't. The
  // two resolve Vite's own files to different paths, so each keeps its own dep cache.
  cacheDir: `node_modules/.vite/${process.versions.bun ? 'bun' : 'node'}`,

  // Tauri development: keep Rust errors on screen, and use a fixed port.
  clearScreen: false,
  server: {
    port: PORT,
    strictPort: true,
    host: false,
    watch: {
      ignored: ['**/src-tauri/**', '**/crates/**', '**/target/**', '**/data/**', '**/logs/**'],
    },
  },
});
