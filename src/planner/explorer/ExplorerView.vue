<script setup lang="ts">
  // Explorer (explorer.ts): the filters on the left, and how the games they leave went, with
  // everything on their boards to sort through.
  import { computed, provide, ref, watch } from 'vue';
  import Average from '../parts/Average.vue';
  import type { CatalogIndex } from '../catalog';
  import {
    ADJUSTED,
    EXPLORER_TABS,
    FEWEST,
    HOLDER_FACES,
    type Explorer,
    type ExplorerTab,
    type ListedKind,
  } from './explorer';
  import ExplorerRail from './ExplorerRail.vue';
  import ExplorerTable from './ExplorerTable.vue';
  import Face from '../parts/Face.vue';
  import type { PlanView } from '../planView';
  import Pop from '../../ui/Pop.vue';
  import { AVERAGE, fmtCount, fmtShare, statsLine, useNow } from '../stats';
  import type { StatsOverview } from '../contract/statsTypes';
  import { tips } from '../../ui/tips';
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
    search: [];
  }>();
  const { table, tab, split, kind, on, held, fewest, least, hidden, sort, rows } = props.explorer;
  const { filters, levels, ranked, busy, error, retry } = props.explorer;

  const LABELS: Record<ExplorerTab, string> = {
    champions: 'Champions',
    items: 'Items',
    traits: 'Traits',
    comps: 'Comps',
  };
  const KINDS: Record<ListedKind, string> = {
    all: 'All',
    completed: 'Craftable',
    emblem: 'Emblems',
    artifact: 'Artifacts',
    radiant: 'Radiants',
  };
  const pack = computed(() => props.overview?.pack ?? null);
  const total = computed(() => table.value?.total ?? null);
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
  watch([tab, split, kind, on, sort, filters, levels], () => {
    tips.close();
    if (body.value) body.value.scrollTop = 0;
    scrolled.value = 0;
  });
</script>

<template>
  <div class="explorer">
    <ExplorerRail
      :index="index"
      :explorer="explorer"
      :plan="plan"
      :style-at="styleAt"
      @search="emit('search')"
    />
    <section class="main">
      <div class="sum" :aria-busy="busy">
        <template v-if="total">
          <div class="big">
            <small>Actual avg</small>
            <Average :of="total.average" />
          </div>
          <div>
            <small>Top 4</small><b>{{ total.boards ? fmtShare(total.top4) : '–' }}</b>
          </div>
          <div>
            <small>Win</small><b>{{ total.boards ? fmtShare(total.win) : '–' }}</b>
          </div>
          <div>
            <small>Games</small><b>{{ fmtCount(total.boards) }}</b>
          </div>
          <div
            class="adjusted"
            @pointerenter="
              tips.enter({ kind: 'label', text: ADJUSTED }, $event.currentTarget as Element)
            "
            @pointerleave="tips.leave()"
          >
            <small>Adjusted avg</small>
            <div><Average :of="total.adjusted" /> <small>vs similar boards</small></div>
          </div>
        </template>
        <div class="sample"><slot name="sample" /></div>
      </div>
      <div class="bar">
        <nav role="tablist">
          <button
            v-for="t in EXPLORER_TABS"
            :key="t"
            role="tab"
            :aria-selected="tab === t"
            @click="tab = t"
          >
            {{ LABELS[t] }}
          </button>
        </nav>
        <div class="options">
          <button
            v-if="tab === 'champions'"
            class="pill"
            :aria-pressed="split"
            @click="split = !split"
          >
            By star
          </button>
          <template v-if="tab === 'items'">
            <Pop v-if="held.length > HOLDER_FACES" title="Whose items">
              <template #label>On {{ on ? index.nameOf(on) : 'anyone' }}</template>
              <template #default="{ close }">
                <div class="many">
                  <button
                    v-for="id in [...held, null]"
                    :key="id ?? ''"
                    class="choice"
                    :aria-pressed="on === id"
                    @click="((on = id), close())"
                  >
                    {{ id ? index.nameOf(id) : 'Anyone' }}
                  </button>
                </div>
              </template>
            </Pop>
            <span v-else-if="held.length" class="whose">
              <button
                v-for="id in held"
                :key="id"
                class="pill face-pill"
                :aria-pressed="on === id"
                :aria-label="`On ${index.nameOf(id)}`"
                @click="on = id"
              >
                <Face :id="id" :index="index" />
              </button>
              <button class="pill" :aria-pressed="on === null" @click="on = null">Anyone</button>
            </span>
            <Pop title="Which items">
              <template #label>{{ kind === 'all' ? 'All items' : KINDS[kind] }}</template>
              <template #default="{ close }">
                <button
                  v-for="(label, k) in KINDS"
                  :key="k"
                  class="choice"
                  :aria-pressed="kind === k"
                  @click="((kind = k), close())"
                >
                  {{ label }}
                </button>
              </template>
            </Pop>
          </template>
          <Pop title="Fewest games a row can have">
            <template #label>{{ fmtCount(least) }}+ games</template>
            <template #default="{ close }">
              <button
                class="choice"
                :aria-pressed="fewest === null"
                @click="((fewest = null), close())"
              >
                Auto
              </button>
              <button
                v-for="n in FEWEST"
                :key="n"
                class="choice"
                :aria-pressed="fewest === n"
                @click="((fewest = n), close())"
              >
                {{ fmtCount(n) }}+
              </button>
            </template>
          </Pop>
        </div>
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
  .sum {
    flex: none;
    display: flex;
    align-items: center;
    gap: 22px;
    height: 66px;
  }
  .sum small {
    display: block;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .sum b {
    display: block;
    font-size: 19px;
    line-height: 26px;
  }
  .sum .big b {
    font-size: 26px;
  }
  .adjusted {
    padding-left: 22px;
    border-left: 1px solid var(--gold-line);
  }
  .adjusted div {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .sample {
    margin-left: auto;
  }
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    border-bottom: 1px solid var(--line);
  }
  nav {
    display: flex;
    gap: 22px;
  }
  nav button {
    height: 38px;
    margin-bottom: -1px;
    padding: 0;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--muted);
    font-family: var(--display);
    font-size: var(--fs-small);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  nav button:hover {
    color: var(--text);
  }
  nav button[aria-selected='true'] {
    color: var(--text);
    border-bottom-color: var(--accent);
  }
  .options,
  .whose {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .whose {
    margin-right: 6px;
  }
  .face-pill {
    padding: 1px;
  }
  .face-pill[aria-pressed='true'] {
    box-shadow: 0 0 0 1px var(--accent);
  }
  .face-pill .face {
    width: 24px;
    height: 24px;
    border-width: 1px;
  }
  .many {
    max-height: 420px;
    overflow-y: auto;
  }
  .choice {
    display: block;
    width: 100%;
    min-width: 110px;
    padding: 6px 10px;
    border: 0;
    background: none;
    font-size: var(--fs-small);
    text-align: left;
    white-space: nowrap;
  }
  .choice:hover {
    background: var(--hover);
  }
  .choice[aria-pressed='true'] {
    color: var(--gold-bright);
  }
  .rows {
    flex: 1;
    min-height: 0;
    margin-right: -8px;
    padding-right: 8px;
    overflow-y: auto;
  }
  /* Only an answer that takes a while dims the last one. */
  .rows[aria-busy='true'],
  .sum[aria-busy='true'] > :not(.sample) {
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
