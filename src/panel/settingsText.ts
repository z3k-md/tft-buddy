// What Settings says about the shop read and the stats server.
import type { Region, Sample, Status } from '../api';
import { ago, RANKS, statsLine } from '../planner/stats';
import type { StatsOverview } from '../planner/contract/statsTypes';

/** How the stats pack stands; null with nothing to say. */
export function statsText(stats: StatsOverview | null, now: number): string | null {
  if (!stats) return null;
  const { status, pack, fetched_ms } = stats;
  switch (status.kind) {
    case 'off':
      return null;
    case 'loading':
      return pack ? `${statsLine(pack, fetched_ms, now)} · checking for newer` : 'Loading…';
    case 'ready':
      return pack ? statsLine(pack, fetched_ms, now) : null;
    case 'error': {
      const kept = pack ? `; showing the stats from ${ago(fetched_ms ?? now, now)}` : '';
      return `Couldn't refresh (${status.message})${kept}`;
    }
    case 'other_set':
      return `The server only has stats for Set ${status.set}`;
  }
}

export const REGIONS: Record<Region, string> = { na: 'NA', euw: 'EUW', kr: 'KR' };

/** "Emerald+ · NA, EUW, KR", "Master+ lobbies · KR". */
export function sampleText({ by, rank, regions }: Sample): string {
  const whose = `${RANKS[rank]}${by === 'lobby' ? ' lobbies' : ''}`;
  return `${whose} · ${regions.map((r) => REGIONS[r]).join(', ')}`;
}

/** The sample with a region added, or taken out unless it's the last. In the server's order. */
export function toggleRegion(sample: Sample, region: Region): Sample {
  const has = (r: Region) => sample.regions.includes(r) !== (r === region);
  const regions = (['na', 'euw', 'kr'] as const).filter(has);
  return regions.length ? { ...sample, regions } : sample;
}

/** How the shop read is going, and whether shops are being read. */
export function readText(s: Status | null): { live: boolean; text: string } {
  if (!s) return { live: false, text: 'Starting…' };
  if (!s.game) return { live: false, text: 'TFT isn’t open' };
  if (!s.capturing) return { live: false, text: 'Starting capture…' };
  // Shops are only read in a match.
  if (!s.read_fps) return { live: false, text: 'Waiting for a match' };
  const ms = s.read_ms == null ? '' : ` · ${s.read_ms.toFixed(0)} ms`;
  return { live: true, text: `${s.read_fps.toFixed(1)}/s${ms}` };
}
