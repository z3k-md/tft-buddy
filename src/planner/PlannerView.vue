<script setup lang="ts">
  // The team planner (docs/planner.md): a browser on the left, the board on the right, and the
  // Comps library and Explorer over both. Every change is an edit through `bridge`, and the screen
  // renders the state Rust sends back. The search box keeps the keyboard (keys.ts).
  import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
  import BoardArea from './BoardArea.vue';
  import BoardExplorer from './BoardExplorer.vue';
  import { openBoards, tabBeside } from './boardTabs';
  import type { PlannerBridge } from './bridge';
  import { boardToAdd, type CompBoard } from './comp';
  import CompsLibrary from './CompsLibrary.vue';
  import DragGhost from './DragGhost.vue';
  import { useExplorer } from './explorer';
  import ExplorerBar from './ExplorerBar.vue';
  import { keyAction, type KeyAction, type View } from './keys';
  import { useToast } from './notices';
  import { viewPlan } from './planView';
  import PlannerBrowser from './PlannerBrowser.vue';
  import PlannerHeader from './PlannerHeader.vue';
  import SearchBox from './SearchBox.vue';
  import { statsLine, type Stats } from './stats';
  import type { CompRow, StatsComp, Term } from './statsTypes';
  import { boardOf } from './terms';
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
  const boards = computed(() => (state.value ? openBoards(state.value) : []));
  const { overview, pack } = props.stats;
  const packComps = computed(() => pack.value?.comps ?? []);

  /** The game's colour for a trait at a count. */
  const styleAt = (id: string, count: number) => text.value?.styleAt(id, count) ?? null;

  const icons = useIcons();
  watch(index, (idx) => {
    if (idx) preloadImages(idx.units.map((u) => icons.unit(u.id, u.icon)));
  });

  // The library and Explorer cover the planner and search on their own. Going back finds the
  // planner as it was, unless it was to see another plan.
  const view = ref<View>('board');
  const browsing = computed(() => view.value !== 'board');
  /** Kept while it's away, with its terms. */
  const explorer = useExplorer({
    index,
    bridge: props.bridge,
    comps: packComps,
    boards: () => pack.value?.explorer_boards ?? null,
    active: computed(() => view.value === 'explorer' && !!pack.value),
  });

  const search = useSearch({
    searcher: planner.searcher,
    plans: computed(() => state.value?.saved ?? []),
    activeId: computed(() => state.value?.active.id ?? ''),
    comps: packComps,
    add: actions.addUnit,
    addBonus: (id) => actions.adjustEmblem(id, true),
    openPlan,
    addComp: addMetaComp,
    read: (line) => (pack.value ? explorer.read(line) : null),
    explore,
    notify: (words) => toast(words, 'info'),
  });
  const { query, bonusMode, pinned, pinnedTrait } = search;
  const browser = useBrowser(index, props.stats, search);

  /** The library's own search. */
  const filter = ref('');
  /** Each screen's text. */
  const texts = { board: query, comps: filter, explorer: explorer.text };
  const searchText = computed({
    get: () => texts[view.value].value,
    set: (typed) => (texts[view.value].value = typed),
  });
  const placeholder = computed(() =>
    view.value === 'comps'
      ? 'Search comps, champions, or traits'
      : 'Search units, items, comps, traits, cost, or @ emblem'
  );
  function show(next: View) {
    tips.close();
    view.value = next;
    filter.value = explorer.text.value = '';
    focusSearch();
  }
  function explore(what: Term[] | string) {
    show('explorer');
    explorer.start(what);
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
  function copyToPlanner(row: CompRow) {
    void addComp(row, index.value && boardOf(index.value, row));
  }
  /** Ctrl+Enter in Explorer: what's lit goes on the board behind it, a comp as a plan. */
  function addFound() {
    const at = explorer.target.value;
    const idx = index.value;
    if (!at || !idx) return;
    if ('comp' in at) return copyToPlanner(at.comp);
    const { id } = at.term;
    const emblemOf = idx.item(id)?.kind === 'emblem' ? idx.item(id)?.grants_trait : null;
    if (at.term.kind === 'unit') actions.addUnit(id);
    else if (emblemOf) actions.adjustEmblem(emblemOf, true);
    else return toast('Only champions and emblems go on the board', 'info');
    toast(`Added ${idx.nameOf(id)}`, 'ok');
    explorer.text.value = '';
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

  const searchBox = ref<InstanceType<typeof SearchBox | typeof ExplorerBar> | null>(null);
  const area = ref<InstanceType<typeof BoardArea> | null>(null);
  const library = ref<InstanceType<typeof CompsLibrary> | null>(null);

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
    if (view.value === 'explorer') return explorer;
    return view.value === 'comps' ? library.value : search;
  });
  function toggle(to: View) {
    if (state.value) show(view.value === to ? 'board' : to);
  }
  function back() {
    if (view.value === 'explorer') {
      if (!explorer.back()) show('board');
    } else if (view.value === 'comps') {
      if (filter.value) filter.value = '';
      else show('board');
    } else if (!search.back() && !area.value?.deselect() && !browser.closeStats()) {
      void props.bridge.close();
    }
  }
  function put(more: boolean) {
    if (view.value === 'explorer') addFound();
    else if (view.value === 'comps') library.value?.commit();
    else if (more) search.addMore();
    else search.add();
  }
  function switchBoard(step: 1 | -1) {
    if (state.value) void actions.loadPlan(tabBeside(state.value, step));
  }
  const keys: Record<KeyAction, () => void> = {
    nothing: () => undefined,
    comps: () => toggle('comps'),
    explorer: () => toggle('explorer'),
    newBoard: () => void land(actions.newPlan()),
    nextBoard: () => switchBoard(1),
    previousBoard: () => switchBoard(-1),
    saveAs: askName,
    undo: actions.undo,
    up: () => list.value?.move(-1),
    down: () => list.value?.move(1),
    nextList: () => list.value?.jump(1),
    previousList: () => list.value?.jump(-1),
    choose: () => list.value?.commit(),
    chooseAll: () => {
      if (view.value === 'board') search.commitAll();
      else if (view.value === 'explorer') explorer.list();
      else library.value?.commit();
    },
    add: () => put(false),
    addMore: () => put(true),
    shallower: () => explorer.flip(-1),
    deeper: () => explorer.flip(1),
    erase: () => (view.value === 'explorer' ? explorer.erase() : actions.removeLast()),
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
      <ExplorerBar
        v-if="view === 'explorer' && index && naming === null"
        ref="searchBox"
        :index="index"
        :explorer="explorer"
        :style-at="styleAt"
        @add="addFound"
        @code="(code) => land(actions.importCode(code))"
      />
      <SearchBox
        v-else
        ref="searchBox"
        v-model="searchText"
        :placeholder="placeholder"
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
      <KeepAlive>
        <BoardExplorer
          v-if="view === 'explorer'"
          :index="index"
          :explorer="explorer"
          :source="pack && statsLine(pack, null, 0)"
          :style-at="styleAt"
          @copy="copyToPlanner"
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
        :can-explore="!!pack"
        :browser="browser"
        :actions="actions"
        @add-comp="addMetaComp"
        @focus-search="focusSearch()"
      />
      <BoardArea
        ref="area"
        :index="index"
        :plan="plan"
        :boards="boards"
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
