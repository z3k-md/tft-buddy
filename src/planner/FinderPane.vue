<script setup lang="ts">
  // The left side of the planner: four tabs about whatever is searched (finder.ts), what the text
  // matches over them, and how the games with all of it went.
  import { computed, ref, watch } from 'vue';
  import Average from './Average.vue';
  import type { PlannerBridge } from './bridge';
  import type { CatalogIndex } from './catalog';
  import ChampionsTab from './ChampionsTab.vue';
  import type { CompList, ListedComp } from './compList';
  import CompsTab from './CompsTab.vue';
  import { FINDER_TABS, type Finder, type FinderTab } from './finder';
  import FinderHit from './FinderHit.vue';
  import ItemsTab from './ItemsTab.vue';
  import { plural } from './messages';
  import type { PlanView } from './planView';
  import { fmtCount, type Stats } from './stats';
  import { termKey, termName } from './terms';
  import { tips } from './tips';
  import TraitsTab from './TraitsTab.vue';
  import type { CollabStatus } from './types';
  import type { PlanActions } from './usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Finder;
    comps: CompList;
    /** The comp tried on the board, by its place in the list. */
    previewed: string | null;
    collab: CollabStatus | null;
    stats: Stats;
    actions: PlanActions;
    bridge: PlannerBridge;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{
    /** A match clicked: as Enter on it. */
    enter: [];
    openPlan: [id: string];
    preview: [comp: ListedComp];
    /** The trait whose champions light up on the board. */
    light: [traitId: string | null];
  }>();
  const { tab, text, hits, lit, question, answer, error, busy, retry } = props.finder;
  const { found } = props.comps;
  const { overview, pack } = props.stats;

  const LABELS: Record<FinderTab, string> = {
    comps: 'Comps',
    champions: 'Champions',
    items: 'Items',
    traits: 'Traits',
  };
  const about = computed(() =>
    answer.value?.terms.map((t) => termName(props.index, t)).join(' + ')
  );

  function enter(at: number) {
    props.finder.light(at);
    emit('enter');
  }

  const body = ref<HTMLElement | null>(null);
  watch([tab, () => question.value.map(termKey).join()], () => {
    tips.close();
    emit('light', null);
    if (body.value) body.value.scrollTop = 0;
  });
</script>

<template>
  <aside class="finder">
    <nav class="tabs" role="tablist">
      <button
        v-for="t in FINDER_TABS"
        :key="t"
        role="tab"
        :aria-selected="tab === t"
        @click="tab = t"
      >
        {{ LABELS[t] }}
      </button>
    </nav>
    <div v-if="hits.length" class="hits">
      <FinderHit
        v-for="(hit, i) in hits"
        :key="termKey(hit.term)"
        :index="index"
        :hit="hit"
        :typed="text"
        :lit="i === lit"
        :adds="finder.addable(hit)"
        :copies="plan.copies.get(hit.term.id) ?? 0"
        :style-at="styleAt"
        @enter="enter(i)"
        @filter="finder.take(hit)"
        @drop="(hex) => actions.addUnit(hit.term.id, hex)"
      />
    </div>
    <div v-else-if="text.trim() && !found" class="message">Nothing matches</div>
    <div v-if="answer" class="about">
      <span class="muted">Games with</span>
      <b class="what" :title="about">{{ about }}</b>
      <Average :of="answer.explored.average" />
      <span class="muted"
        >{{ fmtCount(answer.explored.boards) }} {{ plural(answer.explored.boards, 'game') }}</span
      >
    </div>
    <div v-if="error" class="message" role="alert">
      <b>{{ error }}</b>
      <button @click="retry">Retry</button>
    </div>
    <div ref="body" class="body" :aria-busy="busy && !!answer">
      <KeepAlive>
        <CompsTab
          v-if="tab === 'comps'"
          :index="index"
          :comps="comps"
          :question="question"
          :in-plan="plan.copies"
          :active-id="plan.id"
          :previewed="previewed"
          :overview="overview"
          @open="(id) => emit('openPlan', id)"
          @preview="(comp) => emit('preview', comp)"
          @remove="(id) => actions.edit({ kind: 'delete', plan_id: id })"
        />
        <ChampionsTab
          v-else-if="tab === 'champions'"
          :index="index"
          :plan="plan"
          :finder="finder"
          :actions="actions"
        />
        <ItemsTab
          v-else-if="tab === 'items'"
          :index="index"
          :plan="plan"
          :finder="finder"
          :pack="pack"
          :actions="actions"
          :bridge="bridge"
          @light="(id) => emit('light', id)"
        />
        <TraitsTab
          v-else
          :index="index"
          :plan="plan"
          :finder="finder"
          :collab="collab"
          :style-at="styleAt"
          @light="(id) => emit('light', id)"
          @pick-collab="actions.pickCollab"
        />
      </KeepAlive>
    </div>
  </aside>
</template>

<style scoped>
  .finder {
    grid-area: finder;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    padding: 10px 12px 0 14px;
    border-right: 1px solid var(--line);
    background: var(--well);
    font-variant-numeric: tabular-nums;
  }

  .tabs {
    flex: none;
    display: grid;
    /* By their words, so each keeps the same air round it. */
    grid-template-columns: repeat(4, auto);
    margin-bottom: 6px;
    border-bottom: 1px solid var(--line);
  }

  .tabs button {
    height: var(--ctl-lg);
    /* The underline sits on the divider, not above it. */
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
    line-height: 1;
    text-transform: uppercase;
    white-space: nowrap;
  }

  .tabs button:hover {
    color: var(--text);
  }

  .tabs button[aria-selected='true'] {
    color: var(--text);
    border-bottom-color: var(--accent);
  }

  .hits {
    flex: none;
    padding-bottom: 4px;
    border-bottom: 1px solid var(--line);
  }

  .about {
    flex: none;
    display: flex;
    align-items: baseline;
    gap: 7px;
    height: 32px;
    padding: 4px 4px 0;
    white-space: nowrap;
  }

  .about .muted {
    font-size: var(--fs-caption);
  }

  .what {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: var(--fs-small);
    text-overflow: ellipsis;
  }

  .about .average {
    font-size: 20px;
  }

  .body {
    flex: 1;
    min-height: 0;
    padding-bottom: 14px;
    overflow-y: auto;
    scrollbar-width: none;
  }

  /* Only an answer that takes a while dims the last one. */
  .body[aria-busy='true'] {
    opacity: 0.5;
    transition: opacity 0s 0.25s;
  }

  .message {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 4px;
    color: var(--muted);
    font-size: var(--fs-small);
  }
</style>
