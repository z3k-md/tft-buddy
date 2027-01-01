// `bun test`. The settings the panel holds, over a stand-in for Rust's.
import { expect, test } from 'bun:test';
import fixture from '../../src-tauri/tests/fixtures/settings.json';
import type { Region, Settings } from '../contract';
import { holdSettings } from './settings';
import { toggleRegion } from './settingsText';

/** What IPC makes of a value. */
const sent = (settings: Settings): Settings => JSON.parse(JSON.stringify(settings));

async function opened() {
  const rust = { saved: sent(fixture as Settings), refuses: '' };
  const held = holdSettings(
    async () => sent(rust.saved),
    async (settings) => {
      if (rust.refuses) throw rust.refuses;
      return (rust.saved = sent(settings));
    }
  );
  await held.load();
  return { rust, ...held };
}

test('a refused change says why and redraws its control, and the next one is saved', async () => {
  const { rust, settings, change } = await opened();
  const before = settings.value;
  rust.refuses = 'that is the other shortcut';
  expect(await change({ hotkey: 'Ctrl+S' })).toBe('that is the other shortcut');
  expect(settings.value).toEqual(before);
  expect(settings.value).not.toBe(before);

  rust.refuses = '';
  expect(await change({ server: { server_url: 'off' } })).toBe('');
  expect(rust.saved.server).toEqual({ ...fixture.server, server_url: 'off' } as Settings['server']);
  expect(settings.value).toEqual(rust.saved);
});

test('a change keeps what Rust has changed since', async () => {
  const { rust, change } = await opened();
  rust.saved.start_with_windows = true;
  await change({ shop_fps: 30 });
  expect(rust.saved).toMatchObject({ start_with_windows: true, shop_fps: 30 });
});

test('a change begun before the last is saved keeps it', async () => {
  const { rust, change } = await opened();
  await Promise.all([change({ shop_fps: 30 }), change({ hotkey: 'Ctrl+J' })]);
  expect(rust.saved).toMatchObject({ shop_fps: 30, hotkey: 'Ctrl+J' });
});

test('two regions turned off at once both go', async () => {
  const { rust, changeSample } = await opened();
  rust.saved.server.sample.regions = ['na', 'euw', 'kr'];
  const off = (region: Region) => changeSample((sample) => toggleRegion(sample, region));
  await Promise.all([off('na'), off('euw')]);
  expect(rust.saved.server.sample.regions).toEqual(['kr']);
});
