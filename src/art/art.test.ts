// `bun test`. The icons Rust has on disk, over what the catalog names.
import { afterAll, expect, test } from 'bun:test';
import { settled } from '../testing';

const manifest = {
  units: [],
  traits: [],
  emblems: [{ id: 'emblem', icon: 'kept-emblem.png' }],
  items: [{ id: 'sword', icon: 'kept-sword.png' }],
};
Object.assign(globalThis, {
  window: {
    __TAURI_INTERNALS__: {
      invoke: async (command: string) => (command === 'art_manifest' ? manifest : 0),
      transformCallback: () => 0,
      convertFileSrc: (file: string) => `asset:${file}`,
    },
  },
});
// It looks for the app as it loads.
const { useIcons } = await import('.');
afterAll(() => void Reflect.deleteProperty(globalThis, 'window'));

test('an item, an emblem too, shows the icon kept on disk, else the catalog’s', async () => {
  const icons = useIcons();
  await settled();
  const shown = (id: string) => icons.item({ id, icon: 'https://elsewhere' });
  expect(['sword', 'emblem', 'new'].map(shown)).toEqual([
    'asset:kept-sword.png',
    'asset:kept-emblem.png',
    'https://elsewhere',
  ]);
  expect(icons.item(undefined)).toBeNull();
});
