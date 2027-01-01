// Rebuilds the augments the game-state reader knows (crates/gamestate/src/augments.json and
// augments.bin). Run it when a patch adds or changes augments:
//
//   bun scripts/augments.ts
//
// Riot's Data Dragon has the icons, for the version data/setpack.json is of. MetaTFT's export of
// the client files has each augment's tier and the rounds it's offered in, and a few augments Data
// Dragon leaves out: one of those that shares its art with an augment that has an icon goes by
// that, in its own tier's colour, and the rest are listed, as the reader won't know them.

import { join } from 'node:path';

import setpack from '../data/setpack.json';
import { drawPack, get } from './reader-pack';

const CDN = 'https://ddragon.leagueoflegends.com/cdn';
const AT_ONCE = 12;

/** An augment in MetaTFT's export. */
export interface Exported {
  apiName: string;
  name: string;
  /** Its art's name in the client. */
  icon: string;
  rarity: string;
  rounds?: string[];
}

/** An augment for the pack (crates/gamestate/examples/augment_pack.rs). */
export interface Entry {
  info: { id: string; name: string; tier: string; rounds: { stage: number; round: number }[] };
  /** The augment whose Data Dragon icon it has. */
  icon: string;
  recoloured: boolean;
}

/** Every augment with an icon, and those without. `published` has the ids Data Dragon has. */
export function entries(all: Exported[], published: Set<string>): [Entry[], Exported[]] {
  const drawn = all.filter((a) => published.has(a.apiName));
  const found: Entry[] = [];
  const missing: Exported[] = [];
  for (const a of all) {
    const own = published.has(a.apiName);
    const like = drawn.filter((d) => d.icon === a.icon);
    const icon = own ? a : (like.find((d) => d.rarity === a.rarity) ?? like[0]);
    if (!icon) {
      missing.push(a);
      continue;
    }
    const rounds = (a.rounds ?? []).map((r) => {
      const [stage, round] = r.split('-').map(Number);
      return { stage, round };
    });
    const info = { id: a.apiName, name: a.name, tier: a.rarity.toLowerCase(), rounds };
    found.push({ info, icon: icon.apiName, recoloured: icon.rarity !== a.rarity });
  }
  return [found, missing];
}

async function main() {
  const { set, version } = setpack;
  const [listed, exported] = await Promise.all([
    get(`${CDN}/${version}/data/en_US/tft-augments.json`).then((r) => r.json()),
    get(`https://data.metatft.com/lookups/TFTSet${set}_latest_en_us.json`).then((r) => r.json()),
  ]);
  const { data } = listed as { data: Record<string, { id: string; image: { full: string } }> };
  const published = new Map(Object.values(data).map((a) => [a.id, a.image.full]));
  const { augments } = exported as { augments: Exported[] };
  const [found, missing] = entries(augments, new Set(published.keys()));

  await drawPack('augment_pack', async (dir) => {
    const used = new Set(found.map((e) => e.icon));
    // One queue, which the fetches side by side take from.
    const queue = [...published].filter(([id]) => used.has(id)).values();
    const fetchSome = async () => {
      for (const [id, file] of queue) {
        const icon = await get(`${CDN}/${version}/img/tft-augment/${encodeURIComponent(file)}`);
        await Bun.write(join(dir, `${id}.png`), icon);
      }
    };
    await Promise.all(Array.from({ length: AT_ONCE }, fetchSome));
    const list = found.map(({ icon, ...entry }) => ({ ...entry, art: `${icon}.png` }));
    await Bun.write(join(dir, 'augments.json'), JSON.stringify(list));
  });
  console.log(`${found.length} augments of ${version}`);
  if (missing.length) console.log(`No icon: ${missing.map((a) => a.name).join(', ')}`);
}

if (import.meta.main) await main();
