<script setup lang="ts">
  // One search and keyboard selection across both lists: the saved boards, and the stats pack's
  // comps, which their column headings sort.
  import { computed, nextTick, onDeactivated, ref, watch } from 'vue';
  import type { CatalogIndex } from './catalog';
  import type { PlannerBridge } from './bridge';
  import { filterComps, useEmblemSplit, type CompBoard, type EmblemFilter } from './comp';
  import type { StatsComp, StatsOverview } from './statsTypes';
  import type { PlanSummary } from './types';
  import { findPlans } from './plans';
  import { findComps, sortComps, statsLine, useNow, type CompSort } from './stats';
  import PlanList from './PlanList.vue';
  import MetaList from './MetaList.vue';
  import { tips } from './tips';

  const props = defineProps<{
    index: CatalogIndex;
    bridge: PlannerBridge;
    plans: PlanSummary[];
    activeId: string;
    overview: StatsOverview | null;
    query: string;
  }>();
  const emit = defineEmits<{
    load: [id: string];
    create: [];
    rename: [id: string, name: string];
    remove: [id: string];
    add: [comp: StatsComp, board: CompBoard];
    focusSearch: [];
  }>();

  /** This game's boards, then the saved ones. */
  const mine = computed(() => {
    const found = findPlans(props.plans, props.query, props.index, props.activeId);
    return [...found.filter((p) => !p.saved), ...found.filter((p) => p.saved)];
  });
  const pack = computed(() => props.overview?.pack);
  const sort = ref<CompSort>('avg_place');
  const flip = ref(false);
  const boards = computed(() => pack.value?.explorer_boards ?? null);
  const split = useEmblemSplit(props.bridge, () => boards.value);
  const emblems = ref<EmblemFilter>('any');
  const meta = computed(() => {
    const found = findComps(pack.value?.comps ?? [], props.query, props.index);
    return sortComps(filterComps(found, split.value, emblems.value), sort.value, flip.value);
  });
  /** A heading clicked: sorts by it, best first; again, worst first. */
  function sortBy(by: CompSort) {
    flip.value = by === sort.value && !flip.value;
    sort.value = by;
    root.value?.querySelector('.meta .scroll')?.scrollTo(0, 0);
  }
  const now = useNow();
  const line = computed(() =>
    pack.value ? statsLine(pack.value, props.overview?.fetched_ms ?? null, now.value) : ''
  );

  const root = ref<HTMLElement | null>(null);
  const metaList = ref<InstanceType<typeof MetaList> | null>(null);
  const cursor = ref(0);
  const total = computed(() => mine.value.length + meta.value.length);
  watch(total, (n) => (cursor.value = Math.max(0, Math.min(cursor.value, n - 1))));
  function toTop() {
    cursor.value = 0;
    root.value?.querySelectorAll('.scroll').forEach((el) => (el.scrollTop = 0));
  }
  watch(
    () => props.query,
    () => {
      tips.close();
      toTop();
    }
  );
  // The planner keeps it for the next time, when it opens as new.
  onDeactivated(toTop);

  function move(step: number) {
    cursor.value = Math.max(0, Math.min(total.value - 1, cursor.value + step));
    void nextTick(() =>
      root.value?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest' })
    );
  }
  /** Tab: from one list to the other. */
  function jump() {
    if (mine.value.length && meta.value.length) {
      cursor.value = cursor.value < mine.value.length ? mine.value.length : 0;
      move(0);
    }
  }
  function commit() {
    const plan = mine.value[cursor.value];
    if (plan) emit('load', plan.id);
    else metaList.value?.commit();
  }
  defineExpose({ move, jump, commit });
</script>

<template>
  <div ref="root" class="library" :class="{ solo: !pack }">
    <section class="mine" aria-label="My comps">
      <header>
        <h2>
          My comps <span>{{ mine.length }}</span>
        </h2>
        <button class="new" @click="emit('create')">＋ New comp</button>
      </header>
      <PlanList
        class="scroll"
        :index="index"
        :plans="mine"
        :none="query ? 'No boards match.' : 'No boards yet.'"
        :active-id="activeId"
        :cursor="cursor"
        @hover="cursor = $event"
        @load="emit('load', $event)"
        @rename="(id, name) => emit('rename', id, name)"
        @remove="emit('remove', $event)"
        @done="emit('focusSearch')"
      />
    </section>
    <section v-if="pack" aria-label="Meta">
      <header>
        <h2>
          Meta <span>{{ meta.length }}</span>
        </h2>
        <span class="lead" :title="line">{{ line }}</span>
      </header>
      <MetaList
        ref="metaList"
        :index="index"
        :bridge="bridge"
        :boards="boards"
        :emblems="split && emblems"
        :comps="meta"
        :cursor="cursor - mine.length"
        :sort="sort"
        :flip="flip"
        @sort="sortBy"
        @emblems="emblems = $event"
        @hover="cursor = mine.length + $event"
        @add="(comp, board) => emit('add', comp, board)"
      />
    </section>
  </div>
</template>

<style scoped>
  .library {
    grid-column: 1 / -1;
    grid-row: 2;
    display: grid;
    grid-template-columns: 380px minmax(0, 1fr);
    min-height: 0;
  }
  .library.solo {
    grid-template-columns: minmax(0, 1fr);
  }
  section {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 0 12px 12px 16px;
  }
  .mine {
    border-right: 1px solid var(--line);
    background: var(--well);
  }
  header,
  h2 {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  header {
    flex: none;
    height: 60px;
    justify-content: space-between;
    padding-right: 6px;
  }
  h2 {
    color: var(--text);
    margin: 0;
    font-size: var(--fs-title);
  }
  h2 span {
    padding: 2px 6px;
    background: var(--accent-dim);
    color: var(--accent);
    font:
      600 var(--fs-caption) 'Segoe UI',
      sans-serif;
    letter-spacing: 0;
    border-radius: var(--radius);
  }
  .lead {
    color: var(--muted);
    font-size: var(--fs-caption);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .new {
    height: var(--ctl);
    border-color: var(--gold-line);
    color: var(--accent);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .new:hover {
    background: var(--accent-dim);
    color: var(--gold-bright);
  }
  .solo .scroll {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
</style>
