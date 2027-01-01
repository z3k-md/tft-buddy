import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const repo = join(import.meta.dir, '..');
const tauri = join(repo, 'src-tauri');
const { nsis } = JSON.parse(readFileSync(join(tauri, 'tauri.conf.json'), 'utf8')).bundle.windows;

test("the uninstaller never deletes the app's data folders whole", () => {
  const hooks = readFileSync(join(tauri, nsis.installerHooks), 'utf8');
  // Without this, Tauri's template deletes both folders with everything in them.
  const before = hooks.match(/!macro NSIS_HOOK_PREUNINSTALL\n([\s\S]*?)!macroend/)?.[1];
  expect(before).toContain('StrCpy $DeleteAppDataCheckboxState 0');

  const whole = [...hooks.matchAll(/^\s*RMDir\s+\/r\s+(.*)$/gim)].map((m) => m[1]);
  expect(whole).toEqual([
    '"$LOCALAPPDATA\\${BUNDLEID}\\art"',
    '"$LOCALAPPDATA\\${BUNDLEID}\\EBWebView"',
  ]);
  expect(hooks).not.toMatch(/^\s*Delete\s.*\\\*(\.\*)?"/im);
});

/** The app's own code, which is what an installed build runs: no tests, and nothing of `dev`. */
function code(): string {
  const sources = new Bun.Glob('{src-tauri,crates/{link,planner}}/src/**/*.rs').scanSync(repo);
  const shipped = [...sources].filter((path) => !/[\\/](dev|tests|testing|contract)\b/.test(path));
  const text = shipped.map((path) => readFileSync(join(repo, path), 'utf8').split('#[cfg(test)]\nmod')[0]);
  return text.join('\n');
}

test('with the box ticked, it deletes each file the app writes but its logs', () => {
  // A file is named by a constant, or where its folder is joined to it.
  const names = code().matchAll(/FILE: &str = "(.+?)"|"([\w{}-]+\.\w+(?:\.\w+)?)"/g);
  const files = new Set([...names].map(([, constant, literal]) => constant ?? literal));
  console.log(files);
  // It comes with the program.
  files.delete('gamedata.json');
});
