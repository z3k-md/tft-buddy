// Game art for every screen: the icon of each unit, trait, emblem and completed item of the set
// pack in use, by id (`art_manifest`, src-tauri/src/data/art.rs). Icons come from files the app keeps
// on disk, or from Data Dragon while they download; a few ship with the app (BUNDLED).
import { convertFileSrc } from '@tauri-apps/api/core';
import { shallowRef } from 'vue';
import type { ArtIcon, ArtManifest, CatalogItem } from '../contract';
import { invoke, listen } from '../ipc';
import { latest } from '../ui/latest';
import baron from './bundled/DA_BaronNashor19.png';
import infernalIdol from './bundled/TFT19_Demonvision_InfernalIdol.webp';

/**
 * Art the app ships, by unit or summon id, for what Data Dragon draws badly or not at all: its
 * Baron Nashor icon is 64px and crops his mask (this one is cut from his 256px splash), and it
 * has no Infernal Idol (this is the game's own 128px portrait of it). It wins over the set
 * pack's icon everywhere.
 */
const BUNDLED: Record<string, string> = {
  DA_BaronNashor19: baron,
  TFT19_Demonvision_InfernalIdol: infernalIdol,
};

/** An image source by id, for each kind of thing. Emblems are items here. */
type Art = Record<Exclude<keyof ArtManifest, 'emblems'>, Map<string, string | null>>;

/** Null until it first loads, or when it can't: every screen then shows names. */
const art = shallowRef<Art | null>(null);

/** Cached files come through the asset protocol. */
const source = (icon: string) => (/^https?:\/\//.test(icon) ? icon : convertFileSrc(icon));
const byId = (icons: ArtIcon[]) => new Map(icons.map((i) => [i.id, i.icon && source(i.icon)]));

// In a plain browser (`bun run vite`) there is no Tauri backend: dev builds use the bundled set
// pack's Data Dragon URLs. Production builds drop it.
const mock = import.meta.env.DEV && !('__TAURI_INTERNALS__' in window);

async function mockManifest(): Promise<ArtManifest> {
  const { units, traits } = (await import('../../data/setpack.json')).default;
  // Emblems and items show their Data Dragon URLs there.
  return { units, traits, emblems: [], items: [] };
}

const manifest = latest<ArtManifest>(
  () => (mock ? mockManifest() : invoke('art_manifest')),
  ({ units, traits, emblems, items }) => {
    art.value = {
      units: byId(units),
      traits: byId(traits),
      items: byId([...emblems, ...items]),
    };
  }
);

let started = false;
/** Loads the art, and again whenever the app puts a set pack to use or has downloaded its icons. */
function start() {
  if (started) return;
  started = true;
  manifest.loadAfter(listen('art', manifest.load)).catch(() => undefined);
}

/**
 * An icon's URL: the app's own art (BUNDLED) for the few it ships, else the art cache when it has
 * the file, else the catalog's Data Dragon URL.
 */
export function useIcons() {
  start();
  const of = (kind: keyof Art) => (id: string, fallback: string | null) =>
    art.value?.[kind].get(id) ?? fallback;
  const [unit, item] = [of('units'), of('items')];
  return {
    /** A summon's too. */
    unit: (id: string, fallback: string | null) => BUNDLED[id] ?? unit(id, fallback),
    trait: of('traits'),
    /** Any item's: a component's, an emblem's. */
    item: (i?: Pick<CatalogItem, 'id' | 'icon'>) => (i ? item(i.id, i.icon) : null),
  };
}

/** Warms the image cache, so results show art on the first keystroke. */
export function preloadImages(urls: (string | null)[]) {
  const run = () => {
    for (const url of urls) {
      if (!url) continue;
      const img = new Image();
      img.decoding = 'async';
      img.src = url;
    }
  };
  if ('requestIdleCallback' in window) requestIdleCallback(run);
  else setTimeout(run, 50);
}
