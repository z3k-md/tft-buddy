<script setup lang="ts">
  // Explorer (explorer.ts): the filters on the left, and how the games they leave went, with
  // everything on their boards to sort through.
  import { computed, provide, ref, watch } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import type { Explorer } from './explorer';
  import ExplorerOptions from './ExplorerOptions.vue';
  import ExplorerRail from './ExplorerRail.vue';
  import ExplorerSummary from './ExplorerSummary.vue';
  import ExplorerTable from './ExplorerTable.vue';
  import { EXPLORER_TABS, FEWEST, type ExplorerTab } from './rows';
  import Tabs from '../parts/Tabs.vue';
  import type { PlanView } from '../planView';
  import { AVERAGE } from '../grade';
  import { fmtCount } from '../../ui/numbers';
  import { statsLine } from '../sample';
  import { useNow } from '../../ui/ago';
  import type { StatsOverview } from '../../contract';
  import { tips } from '../tips/tips';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    explorer: Explorer;
    plan: PlanView;
    overview: StatsOverview | null;
    actions: PlanActions;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{
    openComp: [key: string];
  }>();
  const { table, tab, split, kind, on, fewest, least, hidden, sort, rows } = props.explorer;
  const { ranked, busy, error, retry } = props.explorer;
  const { cards, levels } = props.explorer.filters;

  const LABELS: Record<ExplorerTab, string> = {
    champions: 'Champions',
    items: 'Items',
    traits: 'Traits',
    comps: 'Comps',
  };
  const pack = computed(() => props.overview?.pack ?? null);
  // An average is good or bad beside these boards', which aren't all the pack's.
  provide(
    AVERAGE,
    computed(() => ({ avg_place: table.value?.overall ?? undefined }))
  );
  const now = useNow();
  /** Whose games these are; or why they aren't the newest, which the line would be about. */
  const source = computed(() => {
    if (!pack.value) return '';
    const status = pack.value.explorer_status;
    if (ranked.value && status.kind === 'error') return status.message;
    if (ranked.value && status.kind === 'loading') return 'Loading newer games…';
    return statsLine(pack.value, props.overview?.fetched_ms ?? null, now.value, false);
  });
  /** Why there is no table. */
  const missing = computed(() => {
    if (ranked.value) return '';
    const status = pack.value?.explorer_status ?? props.overview?.status;
    if (status?.kind === 'off') return 'Stats are off in Settings';
    if (status?.kind === 'other_set') return `Only stats for set ${status.set}`;
    if (status?.kind === 'error') return status.message;
    return 'Loading ranked games…';
  });

  const body = ref<HTMLElement | null>(null);
  const scrolled = ref(0);
  watch([tab, split, kind, on, sort, cards, levels], () => {
    tips.close();
    if (body.value) body.value.scrollTop = 0;
    scrolled.value = 0;
  });
</script>

<template>
  <div class="explorer">
    <ExplorerRail :index="index" :explorer="explorer" :plan="plan" :style-at="styleAt" />
    <section class="main">
      <ExplorerSummary :total="table?.total ?? null" :busy="busy">
        <slot name="sample" />
      </ExplorerSummary>
      <div class="bar">
        <Tabs v-model="tab" :tabs="EXPLORER_TABS" :labels="LABELS" />
        <ExplorerOptions :index="index" :explorer="explorer" />
      </div>
      <div
        ref="body"
        class="rows"
        :aria-busy="busy && !!table"
        @scroll="scrolled = body?.scrollTop ?? 0"
      >
        <p v-if="missing">{{ missing }}</p>
        <p v-else-if="error" role="alert">
          <b>{{ error }}</b> <button @click="retry">Retry</button>
        </p>
        <p v-else-if="busy && !table" class="late">Loading games…</p>
        <p v-else-if="table && !rows.length">
          {{ table.total.boards ? `Nothing with ${fmtCount(least)}+ games` : 'No matching games' }}
          <button v-if="hidden" class="pill" @click="fewest = FEWEST[0]">
            Show {{ fmtCount(hidden) }} with {{ FEWEST[0] }}+
          </button>
        </p>
        <ExplorerTable
          v-else-if="table"
          :index="index"
          :explorer="explorer"
          :scrolled="scrolled"
          :pack="pack"
          :plan="plan"
          :actions="actions"
          :style-at="styleAt"
          @open-comp="(key) => emit('openComp', key)"
        />
      </div>
      <footer>
        <span v-if="busy && table" class="late">Updating…</span>
        <span v-else>{{ source }}</span>
        <span v-if="hidden">{{ fmtCount(hidden) }} more under {{ fmtCount(least) }} games</span>
      </footer>
    </section>
  </div>
</template>

<style scoped>
  .explorer {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: 262px minmax(0, 1fr);
    min-height: 0;
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    padding: 0 14px 0 16px;
    font-variant-numeric: tabular-nums;
  }
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    border-bottom: 1px solid var(--line);
  }
  .tabs {
    --tab: 38px;
    display: flex;
    gap: 22px;
  }
  .rows {
    flex: 1;
    min-height: 0;
    margin-right: -8px;
    padding-right: 8px;
    overflow-y: auto;
  }
  /* Only an answer that takes a while dims the last one. */
  .rows[aria-busy='true'] {
    opacity: 0.5;
    transition: opacity 0s 0.25s;
  }
  .late {
    animation: appear 0s 0.25s backwards;
  }
  @keyframes appear {
    from {
      opacity: 0;
    }
  }
  .rows p {
    color: var(--muted);
  }
  .rows p .pill {
    margin-left: 8px;
  }
  footer {
    flex: none;
    display: flex;
    justify-content: space-between;
    height: 28px;
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--fs-caption);
    line-height: 27px;
  }
</style>
