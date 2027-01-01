// Rebuilds the portraits the game-state reader knows champions by (crates/gamestate/src/faces.bin):
// everyone in data/collab.json, with Riot's art as data/setpack.json has it. Run it when either
// changes:
//
//   bun scripts/faces.ts

import { join } from 'node:path';

import collab from '../data/collab.json';
import setpack from '../data/setpack.json';
import { drawPack, get } from './reader-pack';

const ids = new Set([...collab.always, ...collab.groups.flat()]);
const units = setpack.units.filter((u) => ids.has(u.id));
await drawPack('face_pack', async (dir) => {
  await Promise.all(
    units.map(async ({ id, icon }) => Bun.write(join(dir, `${id}.png`), await get(icon)))
  );
});
console.log(`${units.length} champions of ${setpack.version}`);
const missing = [...ids].filter((id) => !units.some((u) => u.id === id));
if (missing.length) console.log(`Not in the set pack: ${missing.join(', ')}`);
