// Game art for every screen: the icon of each unit, trait, emblem and completed item of the set
// pack in use, by id (`art_manifest`, src-tauri/src/data/art.rs). Icons come from files the app keeps
// on disk, or from Data Dragon while they download; a few ship with the app (BUNDLED).
import { convertFileSrc } from '@tauri-apps/api/core';
import { invoke } from '../perf';
import { listen } from '@tauri-apps/api/event';
import { shallowRef, type ShallowRef } from 'vue';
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

/** The art the app ships for a unit or summon id (BUNDLED), if any. */
export function bundledArt(id: string): string | null {
  return BUNDLED[id] ?? null;
}

export interface ArtUnit {
  id: string;
  /** The champion's name, for a window without the catalog. */
  name: string;
  cost: number;
  icon: string | null;
}

/** A trait's, emblem's or completed item's icon, by its id. */
interface ArtIcon {
  id: string;
  icon: string | null;
}

export interface ArtManifest {
  units: ArtUnit[];
  traits: ArtIcon[];
  /** Left out by the browser mock: emblems show their Data Dragon URLs there. */
  emblems?: ArtIcon[];
  /** Components and completed items; the browser mock leaves these out too. */
  items?: ArtIcon[];
}

/** An icon from the manifest as an image source: cached files through the asset protocol. */
function iconSrc(icon: string | null | undefined): string | null {
  if (!icon) return null;
  return /^https?:\/\//.test(icon) ? icon : convertFileSrc(icon);
}

export class ArtIndex {
  private units: Map<string, ArtUnit>;
  private traits: Map<string, ArtIcon>;
  private emblems: Map<string, ArtIcon>;
  private items: Map<string, ArtIcon>;

  constructor(manifest: ArtManifest) {
    this.units = new Map(manifest.units.map((u) => [u.id, u]));
    this.traits = new Map(manifest.traits.map((t) => [t.id, t]));
    this.emblems = new Map((manifest.emblems ?? []).map((i) => [i.id, i]));
    this.items = new Map((manifest.items ?? []).map((i) => [i.id, i]));
  }

  unit(id: string): ArtUnit | undefined {
    return this.units.get(id);
  }

  trait(id: string): ArtIcon | undefined {
    return this.traits.get(id);
  }

  emblem(id: string): ArtIcon | undefined {
    return this.emblems.get(id);
  }

  item(id: string): ArtIcon | undefined {
    return this.items.get(id);
  }
}

const art = shallowRef<ArtIndex | null>(null);
let started = false;

// In a plain browser (`bun run vite`) there is no Tauri backend: dev builds use the bundled set
// pack's Data Dragon URLs. Production builds drop it.
const mock = import.meta.env.DEV && !('__TAURI_INTERNALS__' in window);

async function mockManifest(): Promise<ArtManifest> {
  const { units, traits } = (await import('../../data/setpack.json')).default;
  return { units, traits };
}

async function load() {
  try {
    const manifest = await (mock ? mockManifest() : invoke<ArtManifest>('art_manifest'));
    art.value = new ArtIndex(manifest);
  } catch {
    // Without art every screen shows names, as before.
  }
}

/**
 * The art in use, loaded on first use and again whenever the app puts a set pack to use or
 * finishes downloading its icons. `null` until it first loads.
 */
function useArt(): Readonly<ShallowRef<ArtIndex | null>> {
  if (!started) {
    started = true;
    void load();
    if (!mock) {
      listen('art', () => void load()).catch(() => undefined);
    }
  }
  return art;
}

/**
 * An icon's URL: the app's own art (BUNDLED) for the few it ships, else the art cache when it has
 * the file, else the catalog's Data Dragon URL.
 */
export function useIcons() {
  const current = useArt();
  const src = (entry: { icon: string | null } | undefined, fallback: string | null) =>
    iconSrc(entry?.icon) ?? fallback;
  return {
    unit: (id: string, fallback: string | null) =>
      bundledArt(id) ?? src(current.value?.unit(id), fallback),
    trait: (id: string, fallback: string | null) => src(current.value?.trait(id), fallback),
    emblem: (id: string, fallback: string | null) => src(current.value?.emblem(id), fallback),
    item: (id: string, fallback: string | null) => src(current.value?.item(id), fallback),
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
