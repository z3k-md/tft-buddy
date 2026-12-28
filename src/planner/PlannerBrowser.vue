<script setup lang="ts">
  // The left side of the planner: every champion or what the search finds, every trait, and the
  // emblems, one of which can open its stats (useBrowser.ts).
  import { computed } from 'vue';
  import type { CatalogIndex } from './catalog';
  import CollabBar from './CollabBar.vue';
  import EmblemGrid from './EmblemGrid.vue';
  import EmblemStats from './EmblemStats.vue';
  import type { PlanView } from './planView';
  import ResultList from './ResultList.vue';
  import type { Stats } from './stats';
  import type { StatsComp } from './statsTypes';
  import TraitList from './TraitList.vue';
  import type { CollabStatus, Hex } from './types';
  import type { Browser, Tab } from './useBrowser';
  import type { PlanActions } from './usePlanActions';
  import type { Search } from './useSearch';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    collab: CollabStatus | null;
    stats: Stats;
    search: Search;
    /** There are ranked boards for Enter to look things up in. */
    canExplore: boolean;
    browser: Browser;
    actions: PlanActions;
  }>();
  const emit = defineEmits<{
    addComp: [comp: StatsComp];
    /** The search box can have the keyboard back. */
    focusSearch: [];
  }>();
  const { results, comps: foundComps, cursor, hover, lookup } = props.search;
  const { shown, pinned, hovered, emblem, pin, openStats, closeStats } = props.browser;
  const { addUnit, removeCopy, adjustEmblem, pickCollab } = props.actions;
  const { comps, emblems } = props.stats;

  const tabs = computed<{ tab: Tab; label: string; count?: number }[]>(() => [
    { tab: 'units', label: 'Champions' },
    { tab: 'traits', label: 'Traits', count: props.plan.activeTraits },
    { tab: 'emblems', label: 'Emblems', count: props.plan.bonus_traits.length },
  ]);

  function open(tab: Tab) {
    props.browser.open(tab);
    emit('focusSearch');
  }
  /** A result clicked: the search stays, so more of what it found can follow. */
  function pick(i: number) {
    props.search.pick(i);
    emit('focusSearch');
  }
  function drop(id: string, hex: Hex) {
    addUnit(id, hex);
    emit('focusSearch');
  }
</script>

<template>
  <aside class="browser">
    <nav class="btabs" role="tablist">
      <button
        v-for="{ tab, label, count } in tabs"
        :key="tab"
        role="tab"
        :class="{ on: shown === tab }"
        :aria-selected="shown === tab"
        @click="open(tab)"
      >
        <!-- The count hangs off the label's end, so the label is centred with or without one. -->
        <span class="btab-label">
          {{ label }}
          <span v-if="count" class="btab-count">{{ count }}</span>
        </span>
      </button>
    </nav>
    <ResultList
      v-if="shown === 'units'"
      class="browser-body"
      :index="index"
      :mode="results.mode"
      :units="results.units"
      :traits="results.traits"
      :comps="foundComps"
      :cursor="cursor"
      :in-plan="plan.copies"
      :plan-id="plan.id"
      :note="results.note"
      :can-explore="canExplore"
      :lookup="lookup"
      :by-trait="plan.byTrait"
      @enter="search.add()"
      @across="search.commit()"
      @look-up="search.lookUpAt"
      @pick="pick"
      @add-unit="addUnit"
      @drop-unit="drop"
      @remove-unit="removeCopy"
      @remove-emblem="(id) => adjustEmblem(id, false)"
      @hover="hover"
    />
    <div v-else-if="shown === 'emblems'" class="browser-body scroll">
      <EmblemStats
        v-if="emblem"
        :index="index"
        :emblem="emblem"
        :stats="emblems.get(emblem.item.id)"
        :comps="comps"
        :held="plan.byTrait.get(emblem.trait.id)?.bonus ?? 0"
        @back="closeStats"
        @adjust="adjustEmblem"
        @add-comp="(comp) => emit('addComp', comp)"
        @add-unit="addUnit"
      />
      <EmblemGrid
        v-else
        :index="index"
        :by-trait="plan.byTrait"
        :with-stats="emblems"
        @hover="(id) => (hovered = id)"
        @adjust="adjustEmblem"
        @stats="openStats"
      />
    </div>
    <div v-else class="browser-body scroll">
      <CollabBar v-if="collab" :status="collab" :index="index" @pick="pickCollab" />
      <TraitList
        :index="index"
        :tallies="plan.tallies"
        :pinned="pinned"
        @hover="(id) => (hovered = id)"
        @pin="pin"
      />
    </div>
  </aside>
</template>

<style scoped>
  .browser {
    grid-area: browser;
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 10px 12px 0 14px;
    border-right: 1px solid var(--line);
    background: var(--well);
  }

  /* Three equal tabs, so no label moves when a count beside another one changes. */
  .btabs {
    flex: none;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    margin-bottom: 12px;
    border-bottom: 1px solid var(--line);
  }

  .btabs button {
    display: flex;
    align-items: center;
    justify-content: center;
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
    cursor: pointer;
  }

  .btabs button:hover {
    color: var(--text);
  }

  .btabs button.on {
    color: var(--text);
    border-bottom-color: var(--accent);
  }

  .btab-label {
    position: relative;
  }

  /* In the body face: Cinzel's figures sit low in a box. */
  .btab-count {
    position: absolute;
    top: 50%;
    left: 100%;
    display: grid;
    place-items: center;
    min-width: 18px;
    height: 18px;
    margin-left: 3px;
    padding: 0 2px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 16%, transparent);
    color: var(--accent);
    font-family: 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif;
    font-size: var(--fs-caption);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0;
    transform: translateY(-50%);
  }

  .browser-body {
    flex: 1;
    min-height: 0;
  }

  .browser-body.scroll {
    overflow-y: auto;
    scrollbar-width: thin;
    padding-bottom: 10px;
  }
</style>
