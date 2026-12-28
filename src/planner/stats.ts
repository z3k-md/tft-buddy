// The stats pack on screen (src-tauri/src/stats.rs): the overview Rust sends, kept current by its
// `stats` event, and the small rules the Comps library, the item strip and the emblem view share.
// Placements are final boards; a delta below 0 placed better. Nothing here is keyed to a match:
// the panel shows it for the champions and emblems the player picks (docs/compliance.md).
import {
  computed,
  onActivated,
  onBeforeUnmount,
  onDeactivated,
  onMounted,
  ref,
  shallowRef,
} from 'vue';
import type { PlannerBridge } from './bridge';
import { byCostThenName, nameKey, type CatalogIndex } from './catalog';
import { nicknames } from './search';
import type {
  OverviewPack,
  BuildRow,
  Builds,
  PlanSummary,
  StatsComp,
  StatsEmblem,
  StatsLineup,
  StatsOverview,
} from './types';
import { useSubscriptions } from '../lifecycle';

/** The spread of placements in a lobby (1 to 8, one each), as Rust's ranking uses it. */
const PLACEMENT_SD = 2.291287847;
/** Rows on fewer boards than this aren't shown (Rust's MIN_COPIES). */
const MIN = 25;
/** Rows on fewer boards than this are shown dimmed after the rest (Rust's THIN_COPIES). */
export const THIN = 100;

/** The noise on an average over `n` placements. */
const noise = (n: number) => PLACEMENT_SD / Math.sqrt(Math.max(1, n));

/** Best first by delta plus its noise, so a big delta on few boards doesn't top a solid one. */
export function byConfidence<T extends { delta: number; count: number }>(rows: readonly T[]): T[] {
  return [...rows].sort((a, b) => a.delta + noise(a.count) - (b.delta + noise(b.count)));
}

/** As Rust ranks builds: rows under MIN dropped, solid rows by confidence, then thin ones. */
export function rankRows<T extends { delta: number; count: number }>(rows: readonly T[]): T[] {
  const kept = rows.filter((r) => r.count >= MIN);
  return [
    ...byConfidence(kept.filter((r) => r.count >= THIN)),
    ...byConfidence(kept.filter((r) => r.count < THIN)),
  ];
}

/** The three items a champion does best with: the first of its ranked builds, unless even that one
 * is on too few boards to say. */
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

const TIERS = ['Iron', 'Bronze', 'Silver', 'Gold', 'Platinum', 'Emerald', 'Diamond', 'Master'];
/** The server's rank score: 400 a tier from Iron IV at 0, Master and above from 2800. */
const TIER_SPAN = 400;

/** "NA · Emerald+": the server's region and the lowest rank it counts. */
export function lobbyLabel(platform: string, floor: number): string {
  const region = platform.replace(/\d+$/, '').toUpperCase();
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
    lobbyLabel(pack.platform, pack.lobby_floor_score),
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

/** A board's units with their catalog entries, by cost then name; ones the set lacks go last. */
export function lineupUnits(
  index: CatalogIndex,
  unitIds: readonly string[],
  carries: readonly string[]
) {
  const carrying = new Set(carries);
  return unitIds
    .map((id) => ({ id, unit: index.unit(id), carry: carrying.has(id) }))
    .sort((a, b) =>
      a.unit && b.unit
        ? byCostThenName(a.unit, b.unit)
        : Number(!a.unit) - Number(!b.unit) || a.id.localeCompare(b.id)
    );
}

/** The same for any two boards with the same champions and emblems, however ordered; a champion's
 * copies don't count. */
const boardKey = (unitIds: readonly string[], bonus: readonly string[]) =>
  unitIds.length ? [...new Set(unitIds)].sort().join('+') + '|' + [...bonus].sort().join('+') : '';

/** The plan with exactly these champions and emblems: the active one if it has them, else the first,
 * one the player saved before one they didn't. */
export function planWith(
  plans: readonly PlanSummary[],
  unitIds: readonly string[],
  bonus: readonly string[],
  activeId: string
): PlanSummary | undefined {
  const key = boardKey(unitIds, bonus);
  if (!key) return undefined;
  const same = plans.filter((p) => boardKey(p.unit_ids, p.bonus_traits) === key);
  return same.find((p) => p.id === activeId) ?? same.find((p) => p.saved) ?? same[0];
}

/** One plan per board, the one `planWith` picks, among the saved ones and among the others. */
export function distinctPlans(plans: readonly PlanSummary[], activeId: string): PlanSummary[] {
  return plans.filter((p) => {
    const group = plans.filter((q) => q.saved === p.saved);
    return (planWith(group, p.unit_ids, p.bonus_traits, activeId) ?? p).id === p.id;
  });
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

/** The plans a search finds, the active one first; an empty one (only the active one can be)
 * isn't listed. Plans with the same board show once; the search comes first, so one that is
 * hidden for that is still found by its own name. */
export function findPlans(
  plans: readonly PlanSummary[],
  query: string,
  index: CatalogIndex,
  activeId: string
): PlanSummary[] {
  return distinctPlans(
    plans.filter((p) => p.unit_ids.length && compMatches(p, query, index)),
    activeId
  ).sort((a, b) => Number(b.id === activeId) - Number(a.id === activeId));
}

/** The pack's comps a search finds, in the pack's order. */
export function findComps(
  comps: readonly StatsComp[],
  query: string,
  index: CatalogIndex
): StatsComp[] {
  return comps.filter((c) => c.lineups.length && compMatches(c, query, index));
}

/** What the Meta list sorts by; each opens with its best (or most) first. */
export type CompSort = 'avg_place' | 'top4_rate' | 'win_rate' | 'count';

/** The comps by one of their numbers; `flip` puts the worst first. */
export function sortComps(comps: readonly StatsComp[], by: CompSort, flip: boolean): StatsComp[] {
  const sign = (by === 'avg_place') === flip ? -1 : 1;
  return [...comps].sort((a, b) => sign * (a[by] - b[by]));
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

/** A colour class for one of a comp's numbers, or a change in one, from red through yellow (an average player's) to
 * green. */
export function grade(by: keyof typeof PAR, value: number): (typeof GRADES)[number] {
  const { par, shade } = PAR[by];
  const off = (value - par) / shade;
  return GRADES[[-2, -0.5, 0.5, 2].filter((step) => off >= step).length];
}

/** Portraits a saved plan's row shows. */
const PORTRAITS = 10;

/** A saved plan's distinct champions by cost then name, and how many don't fit: the cheapest are
 * left out, so the plan's carries and capstones always show. */
export function planFaces(index: CatalogIndex, plan: PlanSummary) {
  const ids = [...new Set(plan.unit_ids)];
  const faces = ids
    .flatMap((id) => index.unit(id) ?? [])
    .sort(byCostThenName)
    .slice(-PORTRAITS);
  return { faces, more: ids.length - PORTRAITS };
}

/** The overview, asked for once and again on each `stats` event. Call in setup. */
export function useStats(bridge: PlannerBridge) {
  const keep = useSubscriptions();
  const overview = shallowRef<StatsOverview | null>(null);
  let asked = 0;
  async function load() {
    const n = ++asked;
    try {
      const o = await bridge.stats();
      if (n === asked) overview.value = o;
    } catch {
      // No stats: every screen works without them.
    }
  }
  onMounted(async () => {
    // Listening first, so a change while the first answer is on its way isn't missed.
    await keep(bridge.onStats(() => void load()));
    void load();
  });
  const pack = computed(() => overview.value?.pack ?? null);
  const comps = computed(() => new Map((pack.value?.comps ?? []).map((c) => [c.key, c])));
  const emblems = computed(
    () => new Map<string, StatsEmblem>((pack.value?.emblems ?? []).map((e) => [e.item_id, e]))
  );
  return { overview, pack, comps, emblems };
}
