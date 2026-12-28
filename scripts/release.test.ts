import { expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  INSTALLER,
  later,
  mac,
  MAC_INSTALLER,
  MAC_UPDATE,
  manifest,
  notesFor,
  takeMac,
  versionIn,
} from './release';

test('versions compare by number, and only plain ones count', () => {
  expect(later('0.10.0', '0.9.9')).toBe(true);
  expect(later('0.2.0', '0.2.0')).toBe(false);
  expect(later('0.1.9', '0.2.0')).toBe(false);
  expect(() => later('v0.2.0', '0.1.0')).toThrow();
});

test('a release needs its notes on top of the changelog', () => {
  const text = '# Changelog\n\n## 0.2.0\n\n- New\n\n## 0.1.0\n\n- Old\n';
  expect(notesFor('0.2.0', text)).toBe('- New');
  expect(() => notesFor('0.1.0', text)).toThrow('0.1.0');
  expect(() => notesFor('0.3.0', '## 0.3.0\n')).toThrow('0.3.0');
});

test('the manifest points at its own version, where the site sends the app', () => {
  const m = manifest('0.2.0', '- New', { windows: 'sig' }, new Date(0));
  const { url } = m.platforms['windows-x86_64'];
  expect(url).toEndWith(`/releases/download/v0.2.0/${INSTALLER}`);
  expect(Object.keys(m.platforms)).toEqual(['windows-x86_64']);
  const conf = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'));
  const [endpoint] = conf.plugins.updater.endpoints;
  const site = JSON.parse(readFileSync('site/vercel.json', 'utf8'));
  const { destination } = site.redirects.find(
    (r: { source: string }) => r.source === new URL(endpoint).pathname
  );
  expect(destination).toBe(
    url.replace(`download/v0.2.0/${INSTALLER}`, 'latest/download/latest.json')
  );
});

test('a Mac build joins the release under its own names, and only when there is one', () => {
  const dir = mkdtempSync(join(tmpdir(), 'tft-buddy-release-'));
  try {
    const [built, files, out] = ['bundle', 'mac', 'out'].map((d) => join(dir, d));
    for (const d of [join(built, 'dmg'), join(built, 'macos'), out]) {
      mkdirSync(d, { recursive: true });
    }
    writeFileSync(join(built, 'dmg', 'TFT Buddy_0.2.0_aarch64.dmg'), 'image');
    writeFileSync(join(built, 'macos', 'TFT Buddy.app.tar.gz'), 'update');
    writeFileSync(join(built, 'macos', 'TFT Buddy.app.tar.gz.sig'), 'mac sig\n');
    expect(takeMac(files, out)).toBeUndefined();
    expect(() => mac(built, files, '0.3.0')).toThrow('0.3.0');
    mac(built, files, '0.2.0');
    const signature = takeMac(files, out);
    expect(readdirSync(out).sort()).toEqual([MAC_UPDATE, MAC_INSTALLER].sort());
    const m = manifest('0.2.0', '- New', { windows: 'sig', mac: signature }, new Date(0));
    const entry = (m.platforms as Record<string, unknown>)['darwin-aarch64'];
    const url = m.platforms['windows-x86_64'].url.replace(INSTALLER, MAC_UPDATE);
    expect(entry).toEqual({ signature: 'mac sig', url });
  } finally {
    rmSync(dir, { recursive: true });
  }
});

test('the app and the UI package carry one version', () => {
  const { version } = JSON.parse(readFileSync('package.json', 'utf8'));
  expect(versionIn(readFileSync('Cargo.toml', 'utf8'))).toBe(version);
});
