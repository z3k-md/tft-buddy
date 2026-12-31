// Whose games the stats count, in words.
import type { OverviewPack, Rank, RankedBy } from '../contract';
import { ago } from '../ui/ago';
import { fmtCount } from '../ui/numbers';

const TIERS = ['Iron', 'Bronze', 'Silver', 'Gold', 'Platinum', 'Emerald', 'Diamond', 'Master'];
/** The server's rank score: 400 a tier from Iron IV at 0, Master and above from 2800. */
const TIER_SPAN = 400;

/** The ranks to count from, lowest first, as the player reads them. */
export const RANKS: Record<Rank, string> = {
  emerald: 'Emerald+',
  diamond: 'Diamond+',
  master: 'Master+',
  grandmaster: 'GM+',
  challenger: 'Challenger',
};

/** The ranks a lobby can average: none can be told to be all Challengers. */
export const lobbyRank = (rank: Rank): Rank => (rank === 'challenger' ? 'grandmaster' : rank);

/** "NA · Emerald+", "NA · Master+ lobbies": the regions, and the lowest rank counted: by the
 * server's lobbies when it doesn't say. */
export function lobbyLabel(
  platform: string,
  floor: number,
  rank: Rank | null,
  by: RankedBy = 'player'
): string {
  const region = platform.replace(/\d+$/, '').toUpperCase();
  if (rank) return `${region} · ${RANKS[rank]}${by === 'lobby' ? ' lobbies' : ''}`;
  const tier = TIERS[Math.min(TIERS.length - 1, Math.max(0, Math.floor(floor / TIER_SPAN)))];
  return `${region} · ${tier}+`;
}

/** "Patch 19.2 · NA · Emerald+ · 215,224 boards · 5 min ago"; `counted` is whether to say how many
 * boards the pack's builds are from. */
export function statsLine(
  pack: OverviewPack,
  fetchedMs: number | null,
  now: number,
  counted = true
): string {
  const parts = [
    `Patch ${pack.patch}`,
    lobbyLabel(pack.platform, pack.lobby_floor_score, pack.rank, pack.rank_by),
  ];
  if (counted) parts.push(`${fmtCount(pack.sampled_boards)} boards`);
  if (fetchedMs !== null) parts.push(ago(fetchedMs, now));
  return parts.join(' · ');
}
