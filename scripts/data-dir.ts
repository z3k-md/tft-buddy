// Where the dev build keeps what it collects: its logs, its dataset. `collected` in
// crates/gamestate/src/dataset/mod.rs is the same folder.
import { homedir } from 'node:os';
import { join } from 'node:path';

const CACHES =
  process.platform === 'darwin'
    ? join(homedir(), 'Library', 'Caches')
    : (process.env.LOCALAPPDATA ?? '');

export const DATA_DIR = join(CACHES, 'tft-buddy-lab');
