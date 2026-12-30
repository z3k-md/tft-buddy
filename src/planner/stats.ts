// The stats pack on screen (src-tauri/src/stats.rs): the overview Rust sends, kept current by its
// `stats` event, and the small rules its lists share. Placements are final boards; a delta below 0
// placed better. Nothing here is keyed to a match: the panel shows it for what the player picks
// (docs/compliance.md).
import {
  computed,
  onActivated,
  onBeforeUnmount,
  onDeactivated,
  onMounted,
  ref,
  shallowRef,
  type InjectionKey,
  type Ref,
} from 'vue';
import type { PlannerBridge } from './bridge';
import { byCostThenName, nameKey, type CatalogIndex } from './catalog';
import { latest } from './latest';
import { nicknames } from './search';
import type {
  OverviewPack,
  BuildRow,
  Builds,
  SampleAverage,
  StatsComp,
  StatsLineup,
  StatsOverview,
} from './statsTypes';
import type { PlanSummary } from './types';
import type { Rank, RankedBy } from '../api';
import { useSubscriptions } from '../lifecycle';

/** Rows on fewer boards than this aren't shown (Rust's MIN_COPIES). */
const MIN = 25;
/** Rows on fewer boards than this are shown dimmed after the rest (Rust's THIN_COPIES). */
export const THIN = 100;

/** The build a champion does best with: the first of its ranked ones, unless even that one is on
 * too few boards to say. */
export function preferredBuild(builds: Builds | null): BuildRow | null {
  const best = builds?.builds[0];
  return best && best.count >= MIN ? best : null;
}

/** The time, ticking once a minute, for "5 min ago" lines. Call in setup. */
export function useNow() {
  const now = ref(Date.now());
  let timer = 0;
  const stop = () => window.clearInterval(timer);
  function start() {
    stop();
    timer = window.setInterval(() => (now.value = Date.now()), 60_000);
  }
  onMounted(start);
  onBeforeUnmount(stop);
  // In a view that's kept while away, it stops there.
  onActivated(() => {
    now.value = Date.now();
    start();
  });
  onDeactivated(stop);
  return now;
}

/** "−0.42", "+0.17": two places, a real minus sign. */
export function fmtDelta(d: number): string {
  const r = Math.round(d * 100) / 100;
  if (r === 0) return '±0.00';
  return `${r < 0 ? '−' : '+'}${Math.abs(r).toFixed(2)}`;
}

/** A delta's colour class; one that reads ±0.00 is neither. */
export const tone = (d: number) => (Math.abs(d) < 0.005 ? '' : d < 0 ? 'good' : 'bad');

export const fmtAvg = (avg: number) => avg.toFixed(2);

/** "16,882", or "16.9k" when short. */
export function fmtCount(n: number, short = false): string {
  if (short && n >= 10_000) return `${(n / 1000).toFixed(n >= 100_000 ? 0 : 1)}k`;
  return n.toLocaleString('en-US');
}

/** "70%", and "0.7%" under one. */
export function fmtShare(share: number): string {
  const percent = share * 100;
  return `${percent < 0.95 ? percent.toFixed(1) : Math.round(percent)}%`;
}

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

/** "just now", "12 min ago", "3 h ago", "2 d ago". */
export function ago(ms: number, now: number): string {
  const min = Math.floor((now - ms) / 60_000);
  if (min < 1) return 'just now';
  if (min < 60) return `${min} min ago`;
  const h = Math.floor(min / 60);
  if (h < 48) return `${h} h ago`;
  return `${Math.floor(h / 24)} d ago`;
}

/** "Patch 19.2 · NA · Emerald+ · 215,224 boards · 5 min ago". */
export function statsLine(pack: OverviewPack, fetchedMs: number | null, now: number): string {
  const parts = [
    `Patch ${pack.patch}`,
    lobbyLabel(pack.platform, pack.lobby_floor_score, pack.rank, pack.rank_by),
    `${fmtCount(pack.sampled_boards)} boards`,
  ];
  if (fetchedMs !== null) parts.push(ago(fetchedMs, now));
  return parts.join(' · ');
}

/** The comp's most played board at level 8 or above (else the highest there is). */
export function pickLineup(comp: StatsComp): StatsLineup | null {
  const late = comp.lineups.filter((l) => l.level >= 8);
  if (!late.length) return comp.lineups.at(-1) ?? null;
  return late.reduce((best, l) => (l.count > best.count ? l : best));
}

/** A board's champions as a comp lists them: its carries, then the dearest first. Ones the set
 * lacks go last. */
export function byCarries(
  index: CatalogIndex,
  unitIds: readonly string[],
  carries: readonly string[]
): string[] {
  const units = unitIds.flatMap((id) => index.unit(id) ?? []);
  const dearest = units.sort((a, b) => byCostThenName(b, a)).map((u) => u.id);
  const first = carries.filter((id) => unitIds.includes(id));
  return [...new Set([...first, ...dearest, ...unitIds])];
}

/** Whether every word of `query` is in the comp's name, a champion's or a trait's, ignoring case and
 * punctuation ("kaisa"), or is a champion's nickname ("tf"). */
export function compMatches(
  comp: StatsComp | PlanSummary,
  query: string,
  index: CatalogIndex
): boolean {
  const words = query.split(/\s+/).map(nameKey).filter(Boolean);
  if (!words.length) return true;
  const ids = 'core' in comp ? comp.core : comp.unit_ids;
  const units = ids.flatMap((id) => index.unit(id) ?? []);
  const traits = 'trait_ids' in comp ? comp.trait_ids : units.flatMap((u) => u.traits);
  const names = [
    comp.name,
    ...units.map((u) => u.name),
    ...traits.map((id) => index.trait(id)?.name ?? ''),
  ];
  // Word by word, so "tf" isn't found where one word ends and the next begins.
  const parts = names.flatMap((n) => n.split(/\s+/).map(nameKey));
  const whole = names.map(nameKey);
  const nicks = units.flatMap((u) => nicknames(u.name));
  return words.every(
    (w) =>
      parts.some((p) => p.includes(w)) || whole.some((n) => n.startsWith(w)) || nicks.includes(w)
  );
}

/** The pack's comps a search finds, in the pack's order. */
export function findComps(
  comps: readonly StatsComp[],
  query: string,
  index: CatalogIndex
): StatsComp[] {
  return comps.filter((c) => c.lineups.length && compMatches(c, query, index));
}

/** What the ranked comps sort by, the best (or most) first. */
export type CompSort = 'avg_place' | 'top4_rate' | 'win_rate' | 'count';

/** The comps by one of their numbers; those without it go last, after the ones marked thin. */
export function sortComps<T extends Record<CompSort, number | null> & { thin?: boolean }>(
  comps: readonly T[],
  by: CompSort
): T[] {
  const sign = by === 'avg_place' ? 1 : -1;
  const value = (c: T) => (c[by] === null ? Infinity : sign * c[by]);
  const last = (c: T) => (c[by] === null ? 2 : c.thin ? 1 : 0);
  return [...comps].sort((a, b) => last(a) - last(b) || value(a) - value(b));
}

/** What an average player gets, and how far off it one shade is. */
const PAR = {
  avg_place: { par: 4.5, shade: -0.1 },
  top4_rate: { par: 0.5, shade: 0.02 },
  win_rate: { par: 0.125, shade: 0.015 },
  /** A change in average placement. */
  delta: { par: 0, shade: -0.15 },
};
const GRADES = ['worst', 'worse', 'par', 'better', 'best'] as const;

/** The colour class for a number `off` shades from an average one, better above 0. */
export const shadeOf = (off: number): (typeof GRADES)[number] =>
  GRADES[[-2, -0.5, 0.5, 2].filter((step) => off >= step).length];

/** What the averages in the planner are held against: how all of the boards counted placed. */
export const AVERAGE: InjectionKey<Readonly<Ref<SampleAverage | null>>> = Symbol('average');

/** A colour class for one of a comp's numbers, or a change in one, from red through yellow (an
 * average player's, or `average`'s) to green. */
export function grade(
  by: keyof typeof PAR,
  value: number,
  average: Partial<SampleAverage> | null = null
): (typeof GRADES)[number] {
  const { par, shade } = PAR[by];
  return shadeOf((value - (by === 'delta' ? par : (average?.[by] ?? par))) / shade);
}

export type Stats = ReturnType<typeof useStats>;

/** The overview, asked for once and again on each `stats` event. Call in setup. */
export function useStats(bridge: PlannerBridge) {
  const keep = useSubscriptions();
  const overview = shallowRef<StatsOverview | null>(null);
  const { load } = latest(
    () => bridge.stats(),
    (o) => (overview.value = o)
  );
  onMounted(async () => {
    // Listening first, so a change while the first answer is on its way isn't missed.
    await keep(bridge.onStats(() => void load()));
    void load();
  });
  const pack = computed(() => overview.value?.pack ?? null);
  return { overview, pack };
}
