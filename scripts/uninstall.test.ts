import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const repo = join(import.meta.dir, '..');
const tauri = join(repo, 'src-tauri');
const { nsis } = JSON.parse(readFileSync(join(tauri, 'tauri.conf.json'), 'utf8')).bundle.windows;
const hooks = readFileSync(join(tauri, nsis.installerHooks), 'utf8');

test("the uninstaller never deletes the app's data folders whole", () => {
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

/** The code an installed build runs that keeps files: no tests, and nothing of `dev`. */
function shipped(): string {
  const sources = ['src-tauri/src', 'crates/link/src', 'crates/planner/src'].flatMap((dir) =>
    [...new Bun.Glob('**/*.rs').scanSync(join(repo, dir))]
      .filter((path) => !/\b(dev|tests|testing|contract)\b/.test(path))
      .map((path) => readFileSync(join(repo, dir, path), 'utf8'))
  );
  return sources.map((source) => source.split('#[cfg(test)]\nmod tests')[0]).join('\n');
}

test('with the box ticked, it deletes every file the app writes', () => {
  // A constant ending in FILE, or a name put together where it's used.
  const named = shipped().matchAll(/FILE: &str = "(.+?)"|format!\("([\w{}-]+\.\w+)"/g);
  const files = new Set([...named].map(([, constant, format]) => constant ?? format));
  // What's put after another file's name, to keep a copy beside it.
  const endings = [...shipped().matchAll(/(?:push\(|sibling\(.*|=> )"(\.\w+)"/g)].map((m) => m[1]);
  expect(new Set(endings)).toEqual(new Set(['.tmp', '.damaged', '.unread', '.bak']));
  for (const ending of ['.tmp', '.damaged']) files.add(`settings.json${ending}`);
  for (const ending of endings) files.add(`plans.json${ending}`);
  const [, log] = shipped().match(/\.basename\("(.+?)"\)/)!;
  files.add(`logs\\${log}_r*.log`);
  // It comes with the program, whose folder goes.
  expect(files.delete('gamedata.json')).toBe(true);
  const deleted = [...hooks.matchAll(/^\s*Delete "\$\w+\\\$\{\w+\}\\(.*)"$/gm)].map((m) => m[1]);
  const left = [...files].filter((name) => !deleted.includes(name.replace(/\{\w+\}/, '*')));
  expect(left).toEqual([]);
});
