<script setup lang="ts">
  // The left side of the planner: its tabs, about whatever is searched (finder.ts), what the text
  // matches over them, and how the games with all of it went.
  import { computed, ref, watch } from 'vue';
  import Average from './Average.vue';
  import type { PlannerBridge } from './bridge';
  import type { CatalogIndex } from './catalog';
  import ChampionsTab from './ChampionsTab.vue';
  import type { CompList, ListedComp } from './compList';
  import CompsTab from './CompsTab.vue';
  import type { Finder, FinderTab } from './finder';
  import FinderHit from './FinderHit.vue';
  import ItemsTab from './ItemsTab.vue';
  import LevelGrid from './LevelGrid.vue';
  import { covers, LEVELS, levelsText } from './levels';
  import { plural } from './messages';
  import type { PlanView } from './planView';
  import { whileShown } from './shown';
  import { fmtCount, type Stats } from './stats';
  import { termKey, termText, unitsOf } from './terms';
  import { tips } from './tips';
  import TopTab from './TopTab.vue';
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
    /** A comp opened as a board, without trying it. */
    openComp: [comp: ListedComp];
    /** The trait whose champions light up on the board. */
    light: [traitId: string | null];
  }>();
  const { tab, tabs, text, hits, lit, question, levels, grid, answer, error, busy, retry } =
    props.finder;
  const { par, pickLevel, pickStar, pickCell } = props.finder;
  const { found } = props.comps;
  const { overview, pack } = props.stats;

  /** The search and the list as each tab gets them. */
  const inTab = <T extends object>(name: FinderTab, of: T) =>
    whileShown(() => tab.value === name, of);
  const forTop = inTab('top', props.finder);
  const topComps = inTab('top', props.comps);
  const forComps = inTab('comps', props.comps);
  const forChampions = inTab('champions', props.finder);
  const forItems = inTab('items', props.finder);
  const forTraits = inTab('traits', props.finder);

  const LABELS: Record<FinderTab, string> = {
    top: 'Top',
    champions: 'Champions',
    comps: 'Comps',
    items: 'Items',
    traits: 'Traits',
  };
  const about = computed(() => {
    const { terms = [], levels = null } = answer.value ?? {};
    return {
      what: terms.map((t) => termText(props.index, t)).join(' + '),
      at: levels && levelsText(levels),
    };
  });

  /** The lists that change with the levels: with nothing searched, two say what's on the board. Top
   * has them only once some are picked. */
  const byLevel = computed(() => {
    if (tab.value === 'top') return !!levels.value;
    return question.value.length > 0 || tab.value === 'comps' || tab.value === 'items';
  });
  const heads = computed(() =>
    LEVELS.map((_, at) => ({ on: !!levels.value && covers(levels.value, at) }))
  );
  /** Whose stars the grid has, once it's for what's searched. */
  const starred = computed(() => {
    const id = grid.value?.unit_id;
    return id ? unitsOf(question.value).find((u) => u.id === id) : undefined;
  });
  /** The cells the answer counts, when that isn't simply the champion. */
  function counted(star: number, at: number): boolean {
    const unit = starred.value;
    if (!unit || !(levels.value || unit.exact || unit.star === 3)) return false;
    const its = unit.exact ? star === unit.star : star >= unit.star;
    return its && (!levels.value || covers(levels.value, at));
  }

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
      <button v-for="t in tabs" :key="t" role="tab" :aria-selected="tab === t" @click="tab = t">
        {{ LABELS[t] }}
      </button>
    </nav>
    <div v-if="hits.length" class="hits">
      <FinderHit
        v-for="(hit, i) in hits"
        :key="hit.comp ?? termKey(hit.term)"
        :index="index"
        :hit="hit"
        :typed="text"
        :lit="i === lit"
        :adds="finder.addable(hit)"
        :copies="hit.comp ? 0 : (plan.copies.get(hit.term.id) ?? 0)"
        :style-at="styleAt"
        @enter="enter(i)"
        @filter="finder.take(hit)"
        @drop="(hex) => actions.addUnit(hit.term.id, hex)"
      />
    </div>
    <div v-else-if="text.trim() && !found" class="message">Nothing matches</div>
    <LevelGrid
      v-if="grid && byLevel"
      class="by-level"
      :grid="grid"
      :heads="heads"
      :lit="counted"
      @level="pickLevel"
      @star="(star) => starred && pickStar(starred.id, star)"
      @cell="(star, at) => starred && pickCell(starred.id, star, at)"
    />
    <div v-if="answer && byLevel" class="about">
      <span v-if="!about.what || !about.at" class="muted">{{
        about.what ? 'Games with' : 'Ended at'
      }}</span>
      <b v-if="about.what" class="what" :title="about.what">{{ about.what }}</b>
      <b v-if="about.at" class="at">{{ about.at }}</b>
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
        <TopTab
          v-if="tab === 'top'"
          :index="index"
          :plan="plan"
          :finder="forTop"
          :comps="topComps"
          :previewed="previewed"
          :overview="overview"
          :pack="pack"
          :actions="actions"
          :bridge="bridge"
          @go="(to) => (tab = to)"
          @open="(id) => emit('openPlan', id)"
          @preview="(comp) => emit('preview', comp)"
          @open-comp="(comp) => emit('openComp', comp)"
          @light="(id) => emit('light', id)"
        />
        <CompsTab
          v-else-if="tab === 'comps'"
          :index="index"
          :comps="forComps"
          :question="question"
          :par="par"
          :in-plan="plan.copies"
          :active-id="plan.id"
          :previewed="previewed"
          :overview="overview"
          @open="(id) => emit('openPlan', id)"
          @preview="(comp) => emit('preview', comp)"
          @open-comp="(comp) => emit('openComp', comp)"
          @remove="(id) => actions.edit({ kind: 'delete', plan_id: id })"
        />
        <ChampionsTab
          v-else-if="tab === 'champions'"
          :index="index"
          :plan="plan"
          :finder="forChampions"
          :actions="actions"
        />
        <ItemsTab
          v-else-if="tab === 'items'"
          :index="index"
          :plan="plan"
          :finder="forItems"
          :pack="pack"
          :actions="actions"
          :bridge="bridge"
          @light="(id) => emit('light', id)"
        />
        <TraitsTab
          v-else
          :index="index"
          :plan="plan"
          :finder="forTraits"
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
    grid-auto-flow: column;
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

  .by-level {
    margin-top: 4px;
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
    min-width: 0;
    overflow: hidden;
    font-size: var(--fs-small);
    text-overflow: ellipsis;
  }

  .at {
    font-size: var(--fs-small);
  }

  .what + .at {
    color: var(--accent);
  }

  .about .average {
    margin-left: auto;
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
