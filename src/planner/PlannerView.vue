<script setup lang="ts">
  // The team planner (docs/planner.md): one search over its tabs on the left, the boards on the
  // right, where a ranked comp can be tried before it's opened. Every change is an edit through
  // `bridge`, and the screen renders the state Rust sends back. The search box keeps the keyboard
  // (keys.ts).
  import { computed, nextTick, onBeforeUnmount, onMounted, provide, ref, watch } from 'vue';
  import BoardArea from './BoardArea.vue';
  import { openBoards, tabBeside } from './boardTabs';
  import type { PlannerBridge } from './bridge';
  import { useCompList, type ListedComp } from './compList';
  import DragGhost from './DragGhost.vue';
  import { useFinder } from './finder';
  import FinderBar from './FinderBar.vue';
  import FinderPane from './FinderPane.vue';
  import { keyAction, type KeyAction } from './keys';
  import { useToast } from './notices';
  import PlannerHeader from './PlannerHeader.vue';
  import { viewPlan } from './planView';
  import { usePreview } from './preview';
  import { AVERAGE, type Stats } from './stats';
  import { unitTerm } from './terms';
  import TipLayer from './TipLayer.vue';
  import { tips } from './tips';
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
    const ids = new Set(Object.values(p.preferred).flat());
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
  const preview = usePreview({ index, bridge, pack, emblems: comps.emblems });
  /** The trait the pointer is on, whose champions light up on the board. */
  const light = ref<string | null>(null);

  /** Back from the comp tried to the plan; false when none is up. */
  function leave(): boolean {
    comps.mark(null);
    return preview.close();
  }
  /** Tries a comp on the board; the one that's up again, goes back. */
  function tryComp(comp: ListedComp) {
    tips.close();
    if (preview.comp.value?.id === comp.id) return void leave();
    comps.mark(comp.id);
    preview.show(comp);
  }
  // The plan changed, or another search began: that's what is to be seen.
  watch(() => {
    const { active } = state.value ?? {};
    return (
      active && [active.id, ...active.units.map((u) => u.unit_id), ...active.bonus_traits].join()
    );
  }, leave);
  watch(finder.text, (typed) => typed && leave());
  watch(pack, leave);

  /** Opens the comp that's up as a board of its own, with what was picked. */
  async function keepComp() {
    const { name = '' } = preview.comp.value ?? {};
    if (await actions.addComp({ name }, await preview.board())) leave();
    focusSearch();
  }
  /** Opens a comp as it's listed, without trying it. */
  async function openComp(comp: ListedComp) {
    preview.show(comp);
    await keepComp();
  }
  async function openPlan(id: string) {
    await actions.loadPlan(id);
    leave();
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

  /** The comp the lit match names. */
  const namedComp = () => {
    const key = finder.hit.value?.comp;
    return key ? comps.named(key) : null;
  };
  /** The lit match on the board, or tried there; one that doesn't go there is searched for. */
  function enterHit(keeps: boolean) {
    const { hit, undecided } = finder;
    const idx = index.value;
    if (!hit.value || !idx) return;
    const comp = namedComp();
    if (comp) return tryComp(comp);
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
    const named = keeps && namedComp();
    if (row && 'board' in row) void openPlan(row.board.id);
    else if (preview.comp.value) void keepComp();
    else if (named) void openComp(named);
    else if (finder.hit.value) enterHit(keeps);
    else if (finder.text.value.trim()) down();
  }
  /** ↑/↓ go through the matches, then on through the comps, trying each. */
  function moveComps(step: 1 | -1) {
    const row = comps.move(step);
    preview.show(row && 'comp' in row ? row.comp : null);
  }
  const listed = () => finder.tab.value === 'comps' || finder.tab.value === 'top';
  // Another match is lit: a comp tried from the last one goes, or Enter would open it.
  function down() {
    if (!comps.marked.value && finder.move(1)) return void leave();
    if (listed()) moveComps(1);
  }
  function up() {
    if (listed() && comps.marked.value) moveComps(-1);
    else if (finder.move(-1)) leave();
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

  async function takeSnapshot() {
    const taken = actions.takeSnapshot();
    if (!taken) return;
    naming.value = null;
    leave();
    await taken;
    focusSearch();
  }

  const searchBox = ref<InstanceType<typeof FinderBar> | null>(null);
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
    if (state.value) void openPlan(tabBeside(state.value, step));
  }
  async function newBoard() {
    if (await actions.newPlan()) leave();
  }
  const keys: Record<KeyAction, () => void> = {
    nothing: () => undefined,
    newBoard,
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
      if (!finder.erase() && !leave()) actions.removeLast();
    },
    back: () => {
      if (!leave() && !finder.back()) void bridge.close();
    },
  };
  function onKey(e: KeyboardEvent) {
    // Not the active element: a field that ends on this press is already gone.
    if (props.paused || isOtherField(e.target as Element)) return;
    searchBox.value?.input?.focus();
    const typed = !!finder.text.value;
    const action = keyAction(e, { typed, matches: !!finder.hit.value });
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
    // Each opening starts on the board with nothing typed; what was searched for is still there.
    void keep(
      bridge.onOpened(() => {
        leave();
        finder.text.value = '';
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
      <FinderBar
        v-if="index"
        ref="searchBox"
        :index="index"
        :finder="finder"
        :naming="naming"
        :style-at="styleAt"
        @code="actions.importCode"
        @named="finishNaming"
      />
      <template #actions><slot name="actions" /></template>
    </PlannerHeader>

    <div v-if="loadError" class="load-error">Couldn't load the planner: {{ loadError }}</div>

    <template v-else-if="index && state && plan">
      <FinderPane
        :index="index"
        :plan="plan"
        :finder="finder"
        :comps="comps"
        :previewed="preview.comp.value?.id ?? null"
        :collab="collab"
        :stats="stats"
        :actions="actions"
        :bridge="bridge"
        :style-at="styleAt"
        @enter="enterHit(true)"
        @open-plan="openPlan"
        @preview="tryComp"
        @open-comp="openComp"
        @light="(id) => (light = id)"
      />
      <BoardArea
        :index="index"
        :plan="plan"
        :boards="boards"
        :board="board"
        :held="held"
        :collab="collab"
        :done="done"
        :preview="preview"
        :terms="finder.terms.value"
        :light="light"
        :actions="actions"
        :bridge="bridge"
        :style-at="styleAt"
        @snapshot="takeSnapshot"
        @light="(id) => (light = id)"
        @ask="askUnit"
        @ask-trait="askTrait"
        @keep="keepComp"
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
