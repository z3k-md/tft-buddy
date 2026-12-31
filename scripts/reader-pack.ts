// What faces.ts and augments.ts share: a pack of pictures for the game-state reader is drawn from a
// folder of Riot's art by an example of crates/gamestate, which writes it over the bundled one.

import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const REPO = resolve(import.meta.dirname, '..');

/** Draws a pack from what `fill` puts in the folder it's given. */
export async function drawPack(example: string, fill: (dir: string) => Promise<void>) {
  const dir = mkdtempSync(join(tmpdir(), `${example}-`));
  try {
    await fill(dir);
    const cargo = ['run', '-q', '-p', 'buddy-gamestate', '--example', example, '--', dir];
    const drawn = spawnSync('cargo', cargo, { cwd: REPO, stdio: 'inherit' });
    if (drawn.status !== 0) throw new Error(`${example} failed`);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

export async function get(url: string): Promise<Response> {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: ${res.status}`);
  return res;
}
