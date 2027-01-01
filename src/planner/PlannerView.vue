<script setup lang="ts">
  // The team planner (docs/planner.md): one search over its tabs on the left, the boards on the
  // right, or Explorer over both. Every change is an edit through `bridge`, and the screen renders
  // the state Rust sends back.
  import type { Levels, Term } from '../contract';
  import { computed, onMounted, provide, ref, watch } from 'vue';
  import BoardArea from './board/BoardArea.vue';
  import { openBoards, tabBeside } from './board/boardTabs';
  import type { PlannerBridge } from './bridge';
  import { useCompList } from './finder/compList';
  import DragGhost from './drag/DragGhost.vue';
  import { useExplorer } from './explorer/explorer';
  import ExplorerBar from './explorer/ExplorerBar.vue';
  import ExplorerView from './explorer/ExplorerView.vue';
  import { useFinder } from './finder/finder';
  import FinderBar from './finder/FinderBar.vue';
  import FinderPane from './finder/FinderPane.vue';
  import { fromPack } from './finder/listedComp';
  import type { SharedKey } from './keys';
  import { useToast } from './notices';
  import PlannerHeader from './PlannerHeader.vue';
  import { viewPlan } from './planView';
  import { explorerScreen, useBoardScreen } from './screens';
  import type { Stats } from './stats';
  import { AVERAGE } from './grade';
  import TipLayer from './tips/TipLayer.vue';
  import { tips } from './tips/tips';
  import Toast from './Toast.vue';
  import { useKeyboard } from './useKeyboard';
  import { usePlanActions } from './usePlanActions';
  import { usePlanner } from './usePlanner';
  import { preloadImages, useIcons } from '../art';
  import { useSubscriptions } from '../lifecycle';
  import type { MarksSwitch } from '../marks';

  const props = defineProps<{
    bridge: PlannerBridge;
    /** The stats pack, from the window that holds the planner: its other screens show it too. */
    stats: Stats;
    /** Something is open over the planner (Settings): its keys are left alone. */
    paused?: boolean;
    /** The highlights switch: off trumps every board's flag. */
    highlights: MarksSwitch;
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
  const { index, state, loadError, text, collab, done, board, held } = planner;
  const actions = usePlanActions(planner, toast, props.highlights);
  const plan = computed(() =>
    index.value && state.value ? viewPlan(index.value, state.value, held.value) : null
  );
  const boards = computed(() =>
    state.value ? openBoards(state.value, props.highlights.on.value) : []
  );
  const { pack } = props.stats;
  provide(
    AVERAGE,
    computed(() => pack.value?.average ?? null)
  );

  const icons = useIcons();
  watch(index, (idx) => {
    if (idx) preloadImages(idx.units.map((u) => icons.unit(u.id, u.icon)));
  });
  // The tooltips' items: a tooltip comes up whole.
  watch([index, pack], ([idx, p]) => {
    if (!idx || !p) return;
    const parts = idx.catalog.items.filter((i) => i.kind === 'component').map((i) => i.id);
    const ids = new Set([...parts, ...Object.values(p.preferred).flat()]);
    preloadImages([...ids].map((id) => icons.item(id, idx.item(id)?.icon ?? null)));
  });

  const { bridge } = props;
  const finder = useFinder({ index, bridge, pack });
  const comps = useCompList({
    index,
    bridge,
    pack,
    plans: computed(() => state.value?.plans ?? []),
    finder,
  });
  const explorer = useExplorer({ index, bridge, pack, search: finder.search });
  const exploring = explorer.open;
  /** The trait the pointer is on, whose champions light up on the board. */
  const light = ref<string | null>(null);

  const boardScreen = useBoardScreen({
    index,
    pack,
    finder,
    comps,
    actions,
    toast,
    close: () => void bridge.close(),
  });
  const { openComp, enterHit, askUnit, askTrait } = boardScreen;
  const screen = computed(() =>
    exploring.value ? explorerScreen(explorer, showBoards) : boardScreen
  );

  function openExplorer() {
    tips.close();
    explorer.enter(finder.question.value, finder.levels.value);
    focusSearch();
  }
  function showBoards() {
    tips.close();
    exploring.value = false;
    focusSearch();
  }
  /** Explorer on who an item does most for. */
  function seekHolders(terms: Term[], levels: Levels | null) {
    tips.close();
    explorer.seekHolders(terms, levels);
    focusSearch();
  }
  /** Opens a comp in Explorer's table as a board. */
  function openNamed(key: string) {
    const comp = pack.value?.comps.find((c) => c.key === key);
    const listed = comp && index.value && fromPack(index.value, comp);
    if (!listed) return;
    showBoards();
    void openComp(listed);
  }

  /** The name suggested for a copy, while the search box asks for one. */
  const naming = ref<string | null>(null);
  function askName() {
    const { name, saved } = state.value?.active ?? { name: 'Plan', saved: false };
    // One already saved is copied; one that isn't takes the name itself.
    naming.value = !saved || name.endsWith(' copy') ? name : `${name} copy`;
  }
  async function finishNaming(name: string | null) {
    naming.value = null;
    if (name) await actions.saveAs(name);
    focusSearch();
  }

  /** A team code pasted over Explorer. */
  async function importCode(code: string) {
    if (await actions.importCode(code)) showBoards();
  }

  async function takeSnapshot() {
    const taken = actions.takeSnapshot();
    if (!taken) return;
    naming.value = null;
    exploring.value = false;
    await taken;
    focusSearch();
  }

  /** What it changes is to be seen. */
  const onBoards = (act: () => void) => () => {
    if (exploring.value) showBoards();
    act();
  };
  const switchBoard = (step: 1 | -1) =>
    onBoards(() => {
      if (state.value) void actions.loadPlan(tabBeside(state.value, step));
    });
  const shared: Record<SharedKey, () => void> = {
    nothing: () => undefined,
    newBoard: onBoards(() => void actions.newPlan()),
    nextBoard: switchBoard(1),
    previousBoard: switchBoard(-1),
    saveAs: askName,
    undo: actions.undo,
  };
  const searchBox = ref<InstanceType<typeof FinderBar | typeof ExplorerBar> | null>(null);
  const { focusSearch, keepFocus } = useKeyboard({
    box: searchBox,
    paused: () => !!props.paused,
    search: () => screen.value.search(),
    act: (action) => ({ ...shared, ...screen.value.keys })[action](),
  });

  const keep = useSubscriptions();
  onMounted(() => {
    // Each opening starts on the board with nothing typed; what was searched for is still there.
    void keep(
      bridge.onOpened(() => {
        comps.mark(null);
        finder.text.value = '';
        exploring.value = false;
        explorer.text.value = '';
        focusSearch();
      })
    );
    void keep(bridge.onSnapshot(takeSnapshot));
  });
</script>

<template>
  <div class="planner" @mousedown="keepFocus">
    <PlannerHeader
      :state="state"
      :marks-notice="marksNotice"
      @close="bridge.close()"
      @drag="emit('drag')"
      @reset-spot="emit('resetSpot')"
    >
      <ExplorerBar
        v-if="index && exploring"
        ref="searchBox"
        :index="index"
        :explorer="explorer"
        :naming="naming"
        @code="importCode"
        @named="finishNaming"
      />
      <FinderBar
        v-else-if="index"
        ref="searchBox"
        :index="index"
        :finder="finder"
        :naming="naming"
        @code="actions.importCode"
        @named="finishNaming"
      />
      <div v-if="pack || exploring" class="segments screens" role="tablist">
        <button
          role="tab"
          :aria-selected="!exploring"
          :class="{ on: !exploring }"
          @click="showBoards"
        >
          Board
        </button>
        <button
          role="tab"
          :aria-selected="exploring"
          :class="{ on: exploring }"
          @click="openExplorer"
        >
          Explorer
        </button>
      </div>
      <template #actions><slot name="actions" /></template>
    </PlannerHeader>

    <div v-if="loadError" class="load-error">Couldn't load the planner: {{ loadError }}</div>

    <template v-else-if="index && state && plan">
      <ExplorerView
        v-if="exploring"
        :index="index"
        :explorer="explorer"
        :plan="plan"
        :overview="stats.overview.value"
        :actions="actions"
        @open-comp="openNamed"
      >
        <template #sample><slot name="sample" /></template>
      </ExplorerView>
      <FinderPane
        v-show="!exploring"
        :index="index"
        :plan="plan"
        :finder="finder"
        :comps="comps"
        :collab="collab"
        :stats="stats"
        :actions="actions"
        :bridge="bridge"
        @enter="enterHit"
        @open-comp="openComp"
        @light="(id) => (light = id)"
        @seek="seekHolders"
      />
      <BoardArea
        v-show="!exploring"
        :visible="!exploring"
        :index="index"
        :plan="plan"
        :boards="boards"
        :board="board"
        :held="held"
        :collab="collab"
        :done="done"
        :pack="pack"
        :terms="finder.terms.value"
        :light="light"
        :actions="actions"
        :bridge="bridge"
        @snapshot="takeSnapshot"
        @light="(id) => (light = id)"
        @ask="askUnit"
        @ask-trait="askTrait"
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
      :preferred="pack?.preferred ?? {}"
      :held-by="pack?.held_by ?? {}"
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
    --search-w: 580px;
    position: relative;
    display: grid;
    width: 100%;
    height: 100%;
    overflow: hidden;
    color: var(--text);
    background: var(--surface);
    user-select: none;
    /* Laid out for 1127×728; the panel zooms it to the game's size (PanelView.vue). */
    grid-template-columns: 430px minmax(0, 1fr);
    grid-template-rows: var(--head-h) minmax(0, 1fr);
    grid-template-areas:
      'head head'
      'finder board';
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

  .screens {
    flex: none;
    height: 40px;
  }

  .screens button {
    height: 34px;
    padding: 0 13px;
    font-size: var(--fs-small);
    font-weight: 600;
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
