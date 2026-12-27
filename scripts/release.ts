// What a release is made of, for .github/workflows/release.yml and scripts/release.sh.
//
//   bun scripts/release.ts tag                    the version in Cargo.toml, as its tag ("v0.2.0")
//   bun scripts/release.ts notes                  its notes; fails unless they top CHANGELOG.md
//   bun scripts/release.ts bump <version>         write a new version into Cargo.toml and package.json
//   bun scripts/release.ts mac <built> <out>      the Mac build's files, for `bundle` to take in
//   bun scripts/release.ts bundle <built> <out> [mac]
//                                                 the installer, latest.json and notes.md to upload,
//                                                 with the Mac build's files when there is one
//
// `bump` and `bundle` also refuse a version whose notes aren't on top of CHANGELOG.md.

import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  writeFileSync,
} from 'node:fs';
import { join, resolve } from 'node:path';
import { newest } from '../src/panel/changelog';

const REPO = resolve(import.meta.dirname, '..');
const RELEASES = 'https://github.com/z3k-md/tft-buddy/releases';
/** The same name every release, so `releases/latest/download/<name>` is always the newest. */
export const INSTALLER = 'TFT-Buddy-Setup.exe';
/** What a Mac's player downloads, and what an installed copy updates itself from. */
export const MAC_INSTALLER = 'TFT-Buddy.dmg';
export const MAC_UPDATE = 'TFT-Buddy.app.tar.gz';

const VERSION_LINE = /^(\[workspace\.package\]\r?\nversion = ")([^"]+)"/m;

export function versionIn(cargoToml: string): string {
  const version = VERSION_LINE.exec(cargoToml)?.[2];
  if (!version) throw new Error('Cargo.toml has no workspace version');
  return version;
}

/** The notes for `version`, as the release page's Markdown list. */
export function notesFor(version: string, changelog: string): string {
  const release = newest(changelog);
  if (release?.version !== version || !release.notes.length) {
    throw new Error(`CHANGELOG.md needs a "## ${version}" section with notes on top`);
  }
  return release.notes.map((n) => `- ${n}`).join('\n');
}

/** What installed copies read to find the update (Tauri's static manifest). A release without a
 * Mac build leaves the Macs out: their copies find nothing newer. */
export function manifest(
  version: string,
  notes: string,
  signatures: { windows: string; mac?: string },
  date: Date
) {
  const file = (signature: string, name: string) => ({
    signature,
    url: `${RELEASES}/download/v${version}/${name}`,
  });
  return {
    version,
    notes,
    pub_date: date.toISOString(),
    platforms: {
      'windows-x86_64': file(signatures.windows, INSTALLER),
      ...(signatures.mac && { 'darwin-aarch64': file(signatures.mac, MAC_UPDATE) }),
    },
  };
}

/** Whether `a` is a later version than `b` (`1.2.3`, nothing after it). */
export function later(a: string, b: string): boolean {
  const parts = (v: string) => {
    if (!/^\d+\.\d+\.\d+$/.test(v)) throw new Error(`${v} isn't a version like 0.2.0`);
    return v.split('.').map(Number);
  };
  const [x, y] = [parts(a), parts(b)];
  const at = x.findIndex((n, i) => n !== y[i]);
  return at !== -1 && x[at] > y[at];
}

const read = (path: string) => readFileSync(join(REPO, path), 'utf8');

/** Cargo.toml and package.json carrying `version`, which must be later than the one they have. */
export function bumped(version: string, cargo: string, pkg: string) {
  if (!later(version, versionIn(cargo))) {
    throw new Error(`${version} isn't later than ${versionIn(cargo)}`);
  }
  return {
    cargo: cargo.replace(VERSION_LINE, (_, before: string) => `${before}${version}"`),
    pkg: pkg.replace(/("version": ")[^"]+"/, (_, before: string) => `${before}${version}"`),
  };
}

function bump(version: string) {
  const { cargo, pkg } = bumped(version, read('Cargo.toml'), read('package.json'));
  notesFor(version, read('CHANGELOG.md'));
  writeFileSync(join(REPO, 'Cargo.toml'), cargo);
  writeFileSync(join(REPO, 'package.json'), pkg);
}

/** The one file in `dir` whose name ends so. */
function only(dir: string, end: string): string {
  const files = readdirSync(dir).filter((f) => f.endsWith(end));
  if (files.length !== 1) {
    throw new Error(`expected one *${end} in ${dir}, found ${files.length}`);
  }
  return join(dir, files[0]);
}

/** The disk image and the update from Tauri's bundle folder, under the names they're released by. */
export function mac(built: string, out: string, version: string) {
  mkdirSync(out, { recursive: true });
  copyFileSync(only(join(built, 'dmg'), `_${version}_aarch64.dmg`), join(out, MAC_INSTALLER));
  const update = only(join(built, 'macos'), '.app.tar.gz');
  copyFileSync(update, join(out, MAC_UPDATE));
  copyFileSync(`${update}.sig`, join(out, `${MAC_UPDATE}.sig`));
}

/** The Mac update's signature, its two files copied to `out`; nothing without a Mac build. */
export function takeMac(from: string | undefined, out: string): string | undefined {
  if (!from || !existsSync(from)) return undefined;
  for (const file of [MAC_INSTALLER, MAC_UPDATE]) copyFileSync(join(from, file), join(out, file));
  return readFileSync(join(from, `${MAC_UPDATE}.sig`), 'utf8').trim();
}

/** Everything a release uploads, in `out`. */
export function bundle(
  version: string,
  notes: string,
  built: string,
  out: string,
  macFrom?: string
) {
  const installer = only(built, `_${version}_x64-setup.exe`);
  const windows = readFileSync(`${installer}.sig`, 'utf8').trim();
  mkdirSync(out, { recursive: true });
  copyFileSync(installer, join(out, INSTALLER));
  const latest = manifest(version, notes, { windows, mac: takeMac(macFrom, out) }, new Date());
  writeFileSync(join(out, 'latest.json'), JSON.stringify(latest, null, 2) + '\n');
  writeFileSync(join(out, 'notes.md'), notes + '\n');
}

if (import.meta.main) {
  const [cmd, a, b, c] = process.argv.slice(2);
  const version = versionIn(read('Cargo.toml'));
  if (cmd === 'tag') console.log(`v${version}`);
  else if (cmd === 'notes') console.log(notesFor(version, read('CHANGELOG.md')));
  else if (cmd === 'bump' && a) bump(a);
  else if (cmd === 'mac' && a && b) mac(a, b, version);
  else if (cmd === 'bundle' && a && b)
    bundle(version, notesFor(version, read('CHANGELOG.md')), a, b, c);
  else {
    console.error(
      'usage: release.ts tag | notes | bump <version> | mac <built> <out> | bundle <built> <out> [mac]'
    );
    process.exit(1);
  }
}
