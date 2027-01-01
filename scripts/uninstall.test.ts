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

// Tauri's own wording doesn't say that the boards go too.
test('the box in the uninstaller says what it deletes', () => {
  const texts = readFileSync(join(tauri, nsis.customLanguageFiles.English), 'utf8');
  expect(texts).toContain(
    'LangString deleteAppData ${LANG_ENGLISH} "Also delete my settings and saved boards"'
  );
});

const CONFIG = 'APPDATA/BUNDLEID';
const CACHE = 'LOCALAPPDATA/BUNDLEID';
/** A file written whole is another beside it first (crates/system/src/files.rs). */
const whole = (path: string) => [path, `${path}.tmp`];

/** One of each file an installed build writes, by the source that writes it. */
const WRITTEN: Record<string, string[]> = {
  'crates/link/src/boards/store.rs': whole(`${CACHE}/boards/named-by-the-server.bin`),
  'crates/link/src/cache.rs': [...whole(`${CACHE}/setpack.json`), ...whole(`${CACHE}/stats.json`)],
  'crates/planner/src/disk.rs': ['', '.tmp', '.bak', '.damaged', '.unread'].map(
    (ending) => `${CONFIG}/plans.json${ending}`
  ),
  'src-tauri/src/data/art.rs': whole(`${CACHE}/art/16.22.1/tft-item/x.png`),
  'src-tauri/src/data/gamedata.rs': whole(`${CACHE}/gamedata-set19.json`),
  'src-tauri/src/logger.rs': ['LOCALAPPDATA/PRODUCTNAME/logs/tft-buddy_r00000.log'],
  'src-tauri/src/planner/this_match.rs': whole(`${CONFIG}/match-in-play`),
  'src-tauri/src/settings/store.rs': [
    ...whole(`${CONFIG}/settings.json`),
    `${CONFIG}/settings.json.damaged`,
  ],
  'src-tauri/src/updates.rs': whole(`${CACHE}/update.json`),
};
const WRITES =
  /\b(write_(atomic|json)|fs::(write|copy|rename)|File::create|OpenOptions::new|log_to_file)\(/;

/** The code an installed build runs that may keep files, by its path: no tests, and nothing of
 * `dev`. The other crates write only in dev builds. */
function shipped(): Map<string, string> {
  const sources = ['src-tauri/src', 'crates/link/src', 'crates/planner/src'].flatMap((dir) =>
    [...new Bun.Glob('**/*.rs').scanSync(join(repo, dir))]
      .map((path) => `${dir}/${path.replaceAll('\\', '/')}`)
      .filter((path) => !/\b(dev|tests|testing|contract)\b/.test(path))
  );
  return new Map(
    sources.map((path) => [
      path,
      readFileSync(join(repo, path), 'utf8').split('#[cfg(test)]\nmod tests')[0],
    ])
  );
}

test('every file the app writes is on the list', () => {
  const sources = [...shipped()];
  const writing = sources.filter(([, source]) => WRITES.test(source)).map(([path]) => path);
  expect(writing.sort()).toEqual(Object.keys(WRITTEN).sort());

  const written = Object.values(WRITTEN).flat();
  const names = sources.flatMap(([, source]) =>
    [...source.matchAll(/(?:FILE|NAME): &str = "(.+?)"/g)].map((m) => m[1])
  );
  // It comes with the program, whose folder goes.
  const bundled = ['gamedata.json'];
  const unlisted = names.filter((name) => !written.some((path) => path.endsWith(`/${name}`)));
  expect(unlisted).toEqual(bundled);

  // What's put after a name, to keep a copy beside it.
  const endings = sources
    .filter(([path]) => path in WRITTEN)
    .flatMap(([path, source]) => [...source.matchAll(/"(\.\w+)"/g)].map((m) => [path, m[1]]));
  const missing = endings.filter(([path, end]) => !WRITTEN[path].some((p) => p.endsWith(end)));
  expect(missing).toEqual([]);
});

test('with the box ticked, it deletes every file the app writes', () => {
  const lines = hooks.matchAll(/^\s*(Delete|RMDir \/r) "\$(\w+)\\\$\{(\w+)\}\\(.*)"$/gm);
  const deleted = [...lines].map(([, how, folder, app, path]) => {
    const pattern = `${folder}/${app}/${path.replaceAll('\\', '/')}`;
    return new Bun.Glob(how === 'Delete' ? pattern : `${pattern}/**`);
  });
  const files = Object.values(WRITTEN).flat();
  expect(files.filter((file) => !deleted.some((glob) => glob.match(file)))).toEqual([]);
});
