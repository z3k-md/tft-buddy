// The stats pack on screen (src-tauri/src/data/stats/mod.rs): the overview Rust sends, kept
// current by its `stats` event. Nothing here is keyed to a match: the panel shows it for what the
// player picks (docs/compliance.md).
import { computed, onMounted, shallowRef } from 'vue';
import type { StatsOverview } from '../contract';
import { useSubscriptions } from '../lifecycle';
import { latest } from '../ui/latest';
import type { PlannerBridge } from './bridge';

export type Stats = ReturnType<typeof useStats>;

/** The overview, asked for once and again on each `stats` event. Call in setup. */
export function useStats(bridge: PlannerBridge) {
  const keep = useSubscriptions();
  const overview = shallowRef<StatsOverview | null>(null);
  const sent = latest(
    () => bridge.stats(),
    (o) => (overview.value = o)
  );
  onMounted(() => void sent.loadAfter(keep(bridge.onStats(sent.load))));
  const pack = computed(() => overview.value?.pack ?? null);
  return { overview, pack };
}
