// Where the dev build keeps what it collects: its logs, its dataset. The app's cache folder.
import { homedir } from 'node:os';
import { join } from 'node:path';

const CACHES =
  process.platform === 'darwin'
    ? join(homedir(), 'Library', 'Caches')
    : (process.env.LOCALAPPDATA ?? '');

export const DATA_DIR = join(CACHES, 'md.zee.tftbuddy');
