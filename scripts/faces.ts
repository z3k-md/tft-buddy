// Rebuilds the portraits the game-state reader knows champions by (crates/gamestate/src/faces.bin):
// everyone in data/collab.json, with Riot's art as data/setpack.json has it. Run it when either
// changes:
//
//   bun scripts/faces.ts

import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

import collab from '../data/collab.json';
import setpack from '../data/setpack.json';

const dir = mkdtempSync(join(tmpdir(), 'faces-'));
try {
  const ids = new Set([...collab.always, ...collab.groups.flat()]);
  const units = setpack.units.filter((u) => ids.has(u.id));
  await Promise.all(
    units.map(async ({ id, icon }) => {
      const res = await fetch(icon);
      if (!res.ok) throw new Error(`${icon}: ${res.status}`);
      await Bun.write(join(dir, `${id}.png`), res);
    })
  );
  const cargo = ['run', '-q', '-p', 'buddy-gamestate', '--example', 'face_pack', '--', dir];
  const drawn = spawnSync('cargo', cargo, { cwd: join(import.meta.dir, '..'), stdio: 'inherit' });
  if (drawn.status !== 0) throw new Error('face_pack failed');
  console.log(`${units.length} champions of ${setpack.version}`);
} finally {
  rmSync(dir, { recursive: true, force: true });
}
