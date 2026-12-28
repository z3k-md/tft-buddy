import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const tauri = join(import.meta.dir, '../src-tauri');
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

test('the box in the uninstaller says what it deletes', () => {
  const texts = readFileSync(join(tauri, nsis.customLanguageFiles.English), 'utf8');
  expect(texts).toContain(
    'LangString deleteAppData ${LANG_ENGLISH} "Also delete my settings and saved boards"'
  );
});
