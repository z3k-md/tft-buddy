<script setup lang="ts">
  // The team planner (docs/planner.md): one search over its tabs on the left, the boards on the
  // right, or Explorer over both. Every change is an edit through `bridge`, and the screen renders
  // the state Rust sends back. The search box keeps the keyboard (keys.ts).
  import type { Levels, Term } from '../contract';
  import { computed, nextTick, onBeforeUnmount, onMounted, provide, ref, watch } from 'vue';
  import BoardArea from './board/BoardArea.vue';
  import { openBoards, tabBeside } from './board/boardTabs';
  import type { PlannerBridge } from './bridge';
  import { boardOf, fromPack, useCompList, type ListedComp } from './finder/compList';
  import DragGhost from './parts/DragGhost.vue';
  import { useExplorer } from './explorer/explorer';
  import ExplorerBar from './explorer/ExplorerBar.vue';
  import ExplorerView from './explorer/ExplorerView.vue';
  import { useFinder } from './finder/finder';
  import FinderBar from './finder/FinderBar.vue';
  import FinderPane from './finder/FinderPane.vue';
  import { isForPage, keyAction, type KeyAction } from './keys';
  import { useToast } from './notices';
  import PlannerHeader from './PlannerHeader.vue';
  import { viewPlan } from './planView';
  import type { Stats } from './stats';
  import { AVERAGE } from './grade';
  import { unitTerm } from './terms';
  import TipLayer from './tips/TipLayer.vue';
  import { tips } from './tips/tips';
  import Toast from './Toast.vue';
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
    index.value && state.value ? viewPlan(index.value, state.value, text.value, held.value) : null
  );
  const boards = computed(() =>
    state.value ? openBoards(state.value, props.highlights.on.value) : []
  );
  const { pack } = props.stats;
  provide(
    AVERAGE,
    computed(() => pack.value?.average ?? null)
  );

  /** The game's colour for a trait at a count. */
  const styleAt = (id: string, count: number) => text.value?.styleAt(id, count) ?? null;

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
    plans: computed(() => state.value?.saved ?? []),
    finder,
  });
  const explorer = useExplorer({ index, bridge, pack, search: finder.search });
  const exploring = explorer.open;
  /** The trait the pointer is on, whose champions light up on the board. */
  const light = ref<string | null>(null);

  // Another search began: Enter is for what it finds.
  watch(finder.text, (typed) => typed && comps.mark(null));

  function showExplorer(on: boolean) {
    tips.close();
    if (on) explorer.enter(finder.question.value, finder.levels.value);
    else exploring.value = false;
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
    showExplorer(false);
    void openComp(listed);
  }

  /** Opens a comp as a board to have a look at. */
  async function openComp(comp: ListedComp) {
    const idx = index.value;
    if (!idx) return;
    tips.close();
    comps.mark(comp.id);
    await actions.browseComp(comp, boardOf(idx, comp, finder.question.value));
  }

  /** A champion clicked on the board: its items. */
  function askUnit(id: string) {
    if (index.value && pack.value) finder.only(unitTerm(index.value, id), 'items');
  }
  /** A trait clicked beside the board: its champions, or a champion's own trait, that champion. */
  function askTrait(id: string, count: number) {
    const [member] = index.value?.membersOf(id) ?? [];
    const term = finder.traitTerm(id, count);
    if (term) finder.only(term, 'champions');
    else if (member) askUnit(member.id);
  }

  /** The lit match on the board, or opened as one; one that doesn't go there is searched for. */
  function enterHit(keeps: boolean) {
    const { hit, undecided } = finder;
    const idx = index.value;
    if (!hit.value || !idx) return;
    const comp = hit.value.comp && comps.named(hit.value.comp);
    if (comp) return void openComp(comp);
    if (!finder.addable(hit.value)) return finder.take(hit.value);
    if (undecided.value) return toast(`Two ${undecided.value}s: ↓ to pick one`, 'info');
    const { id } = hit.value.term;
    const emblemOf = idx.item(id)?.grants_trait;
    if (emblemOf) actions.adjustEmblem(emblemOf, true);
    else actions.addUnit(id);
    if (!keeps) finder.text.value = '';
  }
  function enter(keeps: boolean) {
    const row = comps.marked.value;
    if (row) void ('board' in row ? actions.loadPlan(row.board.id) : openComp(row.comp));
    else if (finder.hit.value) enterHit(keeps);
    else if (finder.text.value.trim()) down();
  }
  // ↑/↓ go through the matches, then on through the comps.
  function down() {
    if (comps.marked.value || !finder.move(1)) comps.move(1);
  }
  function up() {
    if (comps.marked.value) comps.move(-1);
    else finder.move(-1);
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
    if (await actions.importCode(code)) showExplorer(false);
  }

  async function takeSnapshot() {
    const taken = actions.takeSnapshot();
    if (!taken) return;
    naming.value = null;
    exploring.value = false;
    await taken;
    focusSearch();
  }

  const searchBox = ref<InstanceType<typeof FinderBar | typeof ExplorerBar> | null>(null);
  watch(searchBox, () => focusSearch());
  function focusSearch() {
    void nextTick(() => searchBox.value?.input?.focus());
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

  function switchBoard(step: 1 | -1) {
    if (state.value) void actions.loadPlan(tabBeside(state.value, step));
  }
  const keys: Record<KeyAction, () => void> = {
    nothing: () => undefined,
    newBoard: () => void actions.newPlan(),
    nextBoard: () => switchBoard(1),
    previousBoard: () => switchBoard(-1),
    saveAs: askName,
    undo: actions.undo,
    up,
    down,
    previousTab: () => finder.step(-1),
    nextTab: () => finder.step(1),
    enter: () => enter(false),
    enterMore: () => enter(true),
    filter: () => finder.take(finder.hit.value),
    erase: () => {
      if (!finder.erase()) actions.removeLast();
    },
    back: () => {
      if (!finder.back()) void bridge.close();
    },
  };
  /** The same keys, over Explorer; the rest do as they do over the boards. */
  const exploringKeys: Partial<Record<KeyAction, () => void>> = {
    up: () => explorer.move(-1),
    down: () => explorer.move(1),
    previousTab: () => explorer.step(-1),
    nextTab: () => explorer.step(1),
    enter: () => explorer.take(),
    enterMore: () => explorer.take(),
    filter: () => explorer.take(),
    erase: explorer.erase,
    back: () => {
      if (!explorer.back()) showExplorer(false);
    },
  };
  /** What a board key or a pasted code changes is to be seen. */
  const onBoard = new Set<KeyAction>(['newBoard', 'nextBoard', 'previousBoard']);
  function onKey(e: KeyboardEvent) {
    // Not the active element: a field that ends on this press is already gone.
    if (props.paused || isOtherField(e.target as Element)) return;
    const [typed, matches] = exploring.value
      ? [!!explorer.text.value, explorer.hits.value.length > 0]
      : [!!finder.text.value, !!finder.hit.value];
    const action = keyAction(e, { typed, matches });
    // Clicks leave the keyboard in the search box, so it's on a button only to go through them.
    const onButton = e.target instanceof HTMLButtonElement;
    if (isForPage(e, action, onButton)) return;
    searchBox.value?.input?.focus();
    if (!action) return;
    e.preventDefault();
    const act = (exploring.value && exploringKeys[action]) || keys[action];
    if (exploring.value && onBoard.has(action)) showExplorer(false);
    act();
  }

  watch(
    () => props.paused,
    (paused) => !paused && focusSearch()
  );
  const keep = useSubscriptions();
  onMounted(() => {
    window.addEventListener('keydown', onKey);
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
  onBeforeUnmount(() => window.removeEventListener('keydown', onKey));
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
        :style-at="styleAt"
        @code="importCode"
        @named="finishNaming"
      />
      <FinderBar
        v-else-if="index"
        ref="searchBox"
        :index="index"
        :finder="finder"
        :naming="naming"
        :style-at="styleAt"
        @code="actions.importCode"
        @named="finishNaming"
      />
      <div v-if="pack || exploring" class="segments screens" role="tablist">
        <button
          v-for="on in [false, true]"
          :key="String(on)"
          role="tab"
          :aria-selected="exploring === on"
          :class="{ on: exploring === on }"
          @click="showExplorer(on)"
        >
          {{ on ? 'Explorer' : 'Board' }}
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
        :style-at="styleAt"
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
        :style-at="styleAt"
        @enter="enterHit(true)"
        @open-plan="actions.loadPlan"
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
        :style-at="styleAt"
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
