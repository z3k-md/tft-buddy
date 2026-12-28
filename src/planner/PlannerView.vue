<script setup lang="ts">
  // The team planner (docs/planner.md): a browser on the left, the board on the right, and the
  // Comps library and Explorer over both. Every change is an edit through `bridge`, and the screen
  // renders the state Rust sends back. The search box keeps the keyboard (keys.ts).
  import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
  import BoardArea from './BoardArea.vue';
  import BoardExplorer from './BoardExplorer.vue';
  import type { PlannerBridge } from './bridge';
  import { boardToAdd, type CompBoard } from './comp';
  import CompsLibrary from './CompsLibrary.vue';
  import DragGhost from './DragGhost.vue';
  import { keyAction, type KeyAction, type View } from './keys';
  import { useToast } from './notices';
  import { viewPlan } from './planView';
  import PlannerBrowser from './PlannerBrowser.vue';
  import PlannerHeader from './PlannerHeader.vue';
  import SearchBox from './SearchBox.vue';
  import type { Stats } from './stats';
  import type { StatsComp } from './statsTypes';
  import TipLayer from './TipLayer.vue';
  import { tips } from './tips';
  import Toast from './Toast.vue';
  import { useBrowser } from './useBrowser';
  import { usePlanActions } from './usePlanActions';
  import { usePlanner } from './usePlanner';
  import { useSearch } from './useSearch';
  import { preloadImages, useIcons } from '../art';
  import { useSubscriptions } from '../lifecycle';

  const props = defineProps<{
    bridge: PlannerBridge;
    /** The stats pack, from the window that holds the planner: its other screens show it too. */
    stats: Stats;
    /** Something is open over the planner (Settings): its keys are left alone. */
    paused?: boolean;
    /** Why the shop marks can't work. */
    marksNotice?: string | null;
  }>();
  const emit = defineEmits<{
    /** A press on the header's bare space: the window that holds the planner follows the mouse. */
    drag: [];
    /** A double-click there: the window goes back to its own spot. */
    resetSpot: [];
  }>();

  const { note, toast } = useToast();
  const planner = usePlanner(props.bridge, (e) => toast(e.message, 'error'));
  const { index, state, loadError, text, collab, done, board } = planner;
  const actions = usePlanActions(planner, toast);
  const plan = computed(() =>
    index.value && state.value ? viewPlan(index.value, state.value, text.value) : null
  );
  const { overview, pack, comps } = props.stats;

  const icons = useIcons();
  watch(index, (idx) => {
    if (idx) preloadImages(idx.units.map((u) => icons.unit(u.id, u.icon)));
  });

  const search = useSearch({
    searcher: planner.searcher,
    plans: computed(() => state.value?.saved ?? []),
    activeId: computed(() => state.value?.active.id ?? ''),
    comps: computed(() => pack.value?.comps ?? []),
    add: actions.addUnit,
    addBonus: (id) => actions.adjustEmblem(id, true),
    openPlan,
    addComp: addMetaComp,
    notify: (words) => toast(words, 'info'),
  });
  const { query, bonusMode, pinned, pinnedTrait } = search;
  const browser = useBrowser(index, props.stats, search);

  // The library and Explorer cover the planner and search on their own. Going back finds the
  // planner as it was, unless it was to see another plan.
  const view = ref<View>('board');
  const browsing = computed(() => view.value !== 'board');
  const filter = ref('');
  const searchText = computed({
    get: () => (browsing.value ? filter.value : query.value),
    set: (typed) => ((browsing.value ? filter : query).value = typed),
  });
  const PLACEHOLDERS: Record<View, string> = {
    board: 'Search units, comps, traits, cost, or @ emblem',
    comps: 'Search comps, champions, or traits',
    explorer: 'Hold a component, item, emblem or champion',
  };
  function show(next: View) {
    tips.close();
    view.value = next;
    filter.value = '';
    focusSearch();
  }
  /** Shows the plan a change opened, once it has. The board keeps its focus: a field may be open. */
  async function land(change: Promise<boolean>) {
    const opened = await change;
    if (opened && browsing.value) {
      show('board');
      browser.open('units');
    }
    return opened;
  }
  function openPlan(id: string) {
    void land(actions.loadPlan(id));
  }
  async function addComp(comp: { name: string }, board: CompBoard | null) {
    if (await land(actions.addComp(comp, board))) focusSearch();
  }
  function addMetaComp(comp: StatsComp) {
    void addComp(comp, index.value && boardToAdd(index.value, comp, null));
  }
  // Explorer's answers go with the pack they came from: it's gone, or another server's is loading.
  watch(pack, (p) => {
    if (view.value === 'explorer' && (!p || overview.value?.status.kind === 'loading'))
      show('board');
  });

  /** The name suggested for a copy, while the search box asks for one. */
  const naming = ref<string | null>(null);
  function askName() {
    const { name, saved } = state.value?.active ?? { name: 'Plan', saved: false };
    // One already saved is copied; one that isn't takes the name itself.
    naming.value = !saved || name.endsWith(' copy') ? name : `${name} copy`;
  }
  async function finishNaming(name: string | null) {
    naming.value = null;
    if (name) await land(actions.saveAs(name));
    focusSearch();
  }

  async function takeSnapshot() {
    const taken = actions.takeSnapshot();
    if (!taken) return;
    naming.value = null;
    if (browsing.value) show('board');
    await taken;
    focusSearch();
  }

  const searchBox = ref<InstanceType<typeof SearchBox> | null>(null);
  const area = ref<InstanceType<typeof BoardArea> | null>(null);
  const library = ref<InstanceType<typeof CompsLibrary> | null>(null);
  const explorer = ref<InstanceType<typeof BoardExplorer> | null>(null);

  function focusSearch(selectAll = false) {
    void nextTick(() => {
      searchBox.value?.input?.focus();
      if (selectAll) searchBox.value?.input?.select();
    });
  }
  /** Whether `at` is a field other than the search: a plan's name, the Collab filter. */
  function isOtherField(at: Element | null): boolean {
    const field = at?.closest('input, textarea');
    return !!field && field !== searchBox.value?.input;
  }
  /** Clicks anywhere but a text field leave the keyboard where it is, except that one away from
   * another field ends its typing. */
  function keepFocus(e: MouseEvent) {
    if (isOtherField(document.activeElement)) return;
    if (!(e.target as Element).closest('input, textarea')) e.preventDefault();
  }

  /** What the arrows, Tab and Enter move through. */
  const list = computed(() => {
    if (view.value === 'explorer') return explorer.value;
    return view.value === 'comps' ? library.value : search;
  });
  function toggle(to: View) {
    if (state.value) show(view.value === to ? 'board' : to);
  }
  function back() {
    if (browsing.value) {
      if (filter.value) filter.value = '';
      else show('board');
    } else if (!search.back() && !area.value?.deselect() && !browser.closeStats()) {
      void props.bridge.close();
    }
  }
  const keys: Record<KeyAction, () => void> = {
    nothing: () => undefined,
    comps: () => toggle('comps'),
    explorer: () => toggle('explorer'),
    snapshot: () => void takeSnapshot(),
    saveAs: askName,
    undo: actions.undo,
    up: () => list.value?.move(-1),
    down: () => list.value?.move(1),
    nextList: () => list.value?.jump(1),
    previousList: () => list.value?.jump(-1),
    choose: () => list.value?.commit(),
    chooseMore: () => (browsing.value ? list.value?.commit() : search.commitMore()),
    erase: () => (view.value === 'explorer' ? explorer.value?.erase() : actions.removeLast()),
    back,
  };
  function onKey(e: KeyboardEvent) {
    // Not the active element: a field that ends on this press is already gone.
    if (props.paused || isOtherField(e.target as Element)) return;
    searchBox.value?.input?.focus();
    const action = keyAction(e, {
      view: view.value,
      typed: !!searchText.value,
      lists: browsing.value || search.results.value.mode !== 'roster',
      canExplore: !!pack.value,
    });
    if (!action) return;
    e.preventDefault();
    keys[action]();
  }

  watch(
    () => props.paused,
    (paused) => !paused && focusSearch()
  );
  const keep = useSubscriptions();
  onMounted(() => {
    window.addEventListener('keydown', onKey);
    focusSearch(true);
    // Each opening starts a fresh search: a query kept by clicks doesn't outlive the panel.
    void keep(
      props.bridge.onOpened(() => {
        if (browsing.value) show('board');
        query.value = '';
        focusSearch();
      })
    );
    void keep(props.bridge.onSnapshot(takeSnapshot));
  });
  onBeforeUnmount(() => window.removeEventListener('keydown', onKey));
</script>

<template>
  <div class="planner" :class="{ browsing }" @mousedown="keepFocus">
    <PlannerHeader
      :state="state"
      :view="view"
      :can-explore="!!pack"
      :marks-notice="marksNotice"
      @show="show"
      @close="bridge.close()"
      @drag="emit('drag')"
      @reset-spot="emit('resetSpot')"
    >
      <SearchBox
        ref="searchBox"
        v-model="searchText"
        :placeholder="PLACEHOLDERS[view]"
        :emblems="!browsing && bonusMode"
        :trait="browsing ? null : (pinnedTrait?.name ?? null)"
        :naming="naming"
        @unpin="pinned = null"
        @code="(code) => land(actions.importCode(code))"
        @named="finishNaming"
      />
      <template #actions><slot name="actions" /></template>
    </PlannerHeader>

    <div v-if="loadError" class="load-error">Couldn't load the planner: {{ loadError }}</div>

    <template v-else-if="index && state && plan">
      <!-- Kept while it's away, with what is held. -->
      <KeepAlive>
        <BoardExplorer
          v-if="view === 'explorer'"
          ref="explorer"
          :index="index"
          :plan="plan"
          :bridge="bridge"
          :comps="comps"
          :boards="pack?.explorer_boards ?? null"
          :query="filter"
          @add="(comp, { unit_ids }) => addComp(comp, { unit_ids, bonus_traits: [] })"
          @clear-search="filter = ''"
        />
      </KeepAlive>
      <!-- Kept while it's away: building its hundreds of icons took most of the time it took to
           open. It starts over each time all the same. -->
      <KeepAlive>
        <CompsLibrary
          v-if="view === 'comps'"
          ref="library"
          :index="index"
          :bridge="bridge"
          :plans="state.saved"
          :active-id="plan.id"
          :overview="overview"
          :query="filter"
          @load="openPlan"
          @create="land(actions.newPlan())"
          @add="addComp"
          @rename="(id, name) => actions.edit({ kind: 'rename', plan_id: id, name })"
          @remove="(id) => actions.edit({ kind: 'delete', plan_id: id })"
          @focus-search="focusSearch()"
        />
      </KeepAlive>
      <PlannerBrowser
        :index="index"
        :plan="plan"
        :collab="collab"
        :stats="stats"
        :search="search"
        :browser="browser"
        :actions="actions"
        @add-comp="addMetaComp"
        @focus-search="focusSearch()"
      />
      <BoardArea
        ref="area"
        :index="index"
        :plan="plan"
        :board="board"
        :done="done"
        :items="pack?.items ?? null"
        :browser="browser"
        :actions="actions"
        :bridge="bridge"
        @snapshot="takeSnapshot"
        @focus-search="focusSearch()"
      />
    </template>

    <div v-else class="loading">
      <span class="spinner" />
    </div>

    <Toast :note="note" />
    <TipLayer
      v-if="index"
      :index="index"
      :text="text"
      :tallies="plan?.tallies ?? []"
      :in-plan="plan?.copies ?? new Map()"
      :bridge="bridge"
      @add="actions.addUnit"
      @remove="actions.removeCopy"
    />
    <DragGhost v-if="index" :index="index" />
  </div>
</template>

<style scoped>
  .planner {
    --surface: linear-gradient(180deg, #19202c, #0d121a 70%);
    --raised: rgba(255, 255, 255, 0.03);
    --line: rgba(200, 170, 110, 0.15);
    --head-h: 60px;
    position: relative;
    display: grid;
    width: 100%;
    height: 100%;
    overflow: hidden;
    color: var(--text);
    background: var(--surface);
    user-select: none;
    /* Laid out for 1127×728; the panel zooms it to the game's size (PanelView.vue). */
    grid-template-columns: 382px minmax(0, 1fr);
    grid-template-rows: var(--head-h) minmax(0, 1fr);
    grid-template-areas:
      'head head'
      'browser board';
    font-size: var(--fs-body);
    /* The game's window frame: a thin dark edge round a solid band of gold, square-cornered.
       The gold is drawn over the content's edge (::after), so no region's background can
       cover it. */
    border: 2px solid #050a10;
    border-radius: 0;
  }

  .planner::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: 40;
    border: 3px solid var(--gold-dark);
    pointer-events: none;
  }

  /* Keep the board mounted and sized so Back preserves its item strip and scroll position. */
  .browsing .browser,
  .browsing .board-area {
    visibility: hidden;
  }

  .loading,
  .load-error {
    grid-column: 1 / -1;
    grid-row: 2 / -1;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
  }

  .spinner {
    width: 18px;
    height: 18px;
    border: 2px solid rgba(255, 255, 255, 0.1);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 700ms linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
