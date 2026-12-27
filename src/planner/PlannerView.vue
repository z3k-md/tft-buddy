<script setup lang="ts">
  // The team planner (docs/planner.md): search, the hex board, traits and plans, driven
  // from the keyboard. A browser on the left (champions grouped by cost, origin, class or A–Z;
  // every trait, origins then classes; emblems, one copy per click), the board
  // on the right under its own bar (the plan's name and its emblems; Snapshot, Undo, Clear, Code) beside
  // its traits. Comps opens a full-panel library of saved and ranked boards.
  // It is laid out for 1127×728 (panel/design.ts), framed as a window over the game. Every
  // change is a PlanEdit through `bridge`, and the screen renders the PlanState Rust sends back.
  //
  // Keys (the search box keeps the focus): type to search, ↑/↓ move, Enter adds and clears,
  // Shift+Enter (or a click on a result) adds and keeps the query, Backspace on an empty box
  // removes the last unit, Ctrl+Z undoes, "@" searches emblem traits (Enter adds one
  // copy), Ctrl+S saves a copy as a new name, Esc clears the query, then the
  // trait filter, then closes the panel. Pasting a team code imports it. On the board a drag
  // moves or swaps and a right-click removes. A plan has no star levels: it picks champions.
  //
  // With a stats server set (Settings), the stats pack adds three things, each for what the player
  // picks by hand: a Meta list of this patch's comps (Add makes a new plan; the search box
  // filters it), the item strip under the board for the champion clicked on it, and each
  // emblem's stats from its tile. Esc drops the clicked champion before it closes the panel.
  import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
  import BoardBar from './BoardBar.vue';
  import BoardFooter from './BoardFooter.vue';
  import DragGhost from './DragGhost.vue';
  import HexBoard from './HexBoard.vue';
  import BoardExplorer from './BoardExplorer.vue';
  import CompsLibrary from './CompsLibrary.vue';
  import ResultList from './ResultList.vue';
  import TipLayer from './TipLayer.vue';
  import CollabBar from './CollabBar.vue';
  import EmblemGrid from './EmblemGrid.vue';
  import TraitColumn from './TraitColumn.vue';
  import TraitList from './TraitList.vue';
  import { tips } from './tips';
  import ItemStrip from './ItemStrip.vue';
  import EmblemStats from './EmblemStats.vue';
  import Glyph from './Glyph.vue';
  import { pickLineup, planWith, type useStats } from './stats';
  import type { PlannerBridge } from './bridge';
  import { looksLikeTeamCode } from './search';
  import { activeTraits, tallyTraits } from './tally';
  import { errorText } from '../errors';
  import { useSubscriptions } from '../lifecycle';
  import type { EditError, Hex, RosterGroup, StatsComp } from './types';
  import { MAX_NAME_CHARS } from './types';
  import { preloadImages, useIcons } from '../art';
  import { useStorageNotice, useToast } from './notices';
  import { usePlanner } from './usePlanner';
  import { useSearch } from './useSearch';
  import { CTRL } from '../platform';

  const props = defineProps<{
    bridge: PlannerBridge;
    /** The stats pack, from the window that holds the planner: its other screens show it too. */
    stats: ReturnType<typeof useStats>;
    /** Something is open over the planner (Settings): its keys are left alone. */
    paused?: boolean;
    /** Why the shop marks can't work (the panel passes the app status's notice). */
    notice?: string | null;
  }>();
  const emit = defineEmits<{
    /** A press on the header's bare space: the window that holds the planner follows the mouse. */
    drag: [];
    /** A double-click there: the window goes back to its own spot. */
    resetSpot: [];
  }>();

  /** The header drags the panel from anywhere but its controls; a double-click resets it. */
  function onHeadDown(e: MouseEvent) {
    if (e.button !== 0 || (e.target as Element).closest('button, input, .search')) return;
    if (e.detail === 2) emit('resetSpot');
    else emit('drag');
  }

  const icons = useIcons();
  const keep = useSubscriptions();
  const { note, toast } = useToast();
  const {
    index,
    searcher,
    state,
    loadError,
    text,
    collab,
    pickCollab,
    done,
    setDone,
    board,
    snapshot,
    send: edit,
  } = usePlanner(props.bridge, (e: EditError) => toast(e.message, 'error'));

  const search = ref<HTMLInputElement | null>(null);
  const nameInput = ref<HTMLInputElement | null>(null);
  const hoverTrait = ref<string | null>(null);
  const pinnedTrait = ref<string | null>(null);
  /** The search box is asking for a copy's name (Ctrl+S). */
  const naming = ref(false);

  const units = computed(() => state.value?.active.units ?? []);

  /** Every champion the game text says the game unlocks only once its condition is met: each
   * wears a padlock, and its tooltip gives the condition. */
  const unlockable = computed(() => {
    const s = new Set<string>();
    if (!index.value || !text.value) return s;
    for (const u of index.value.units) if (text.value.unit(u.id)?.unlock) s.add(u.id);
    return s;
  });

  const inPlan = computed(() => {
    const m = new Map<string, number>();
    for (const u of units.value) m.set(u.unit_id, (m.get(u.unit_id) ?? 0) + 1);
    return m;
  });
  const bonus = computed(() => state.value?.active.bonus_traits ?? []);
  const tallies = computed(() =>
    index.value
      ? tallyTraits(index.value, units.value, bonus.value, (id, n) =>
          text.value ? text.value.styleAt(id, n) : null
        )
      : []
  );
  const highlight = computed(() => {
    const id = hoverTrait.value ?? pinnedTrait.value;
    if (!id) return null;
    return tallies.value.find((t) => t.trait.id === id)?.contributors ?? [];
  });

  watch(index, (idx) => {
    if (idx) preloadImages(idx.units.map((u) => icons.unit(u.id, u.icon)));
  });

  // -------------------------------------------------------------------------------------------
  // The browser on the left: champions (the roster, or what the search finds), traits, emblems

  const {
    overview: statsOverview,
    pack: statsPack,
    comps: statsComps,
    emblems: statsEmblems,
  } = props.stats;

  type Tab = 'units' | 'traits' | 'emblems';
  const tabs: [Tab, string][] = [
    ['units', 'Champions'],
    ['traits', 'Traits'],
    ['emblems', 'Emblems'],
  ];
  const tab = ref<Tab>('units');
  const shownTab = computed<Tab>(() =>
    query.value.trim() || pinnedTrait.value ? 'units' : tab.value
  );
  function openTab(t: Tab) {
    hoverTrait.value = null;
    tab.value = t;
    query.value = '';
    pinnedTrait.value = null;
    emblemStatsId.value = null;
    focusSearch();
  }

  // -------------------------------------------------------------------------------------------
  // Full-panel views have their own search. Back restores the planner's filters and item builds.
  type View = 'board' | 'comps' | 'explorer';
  const view = ref<View>('board');
  const browsing = computed(() => view.value !== 'board');
  const explorer = ref<InstanceType<typeof BoardExplorer> | null>(null);
  const library = ref<InstanceType<typeof CompsLibrary> | null>(null);
  const currentList = computed(() => (view.value === 'explorer' ? explorer.value : library.value));
  const filterText = ref('');
  const searchText = computed({
    get: () => (browsing.value ? filterText.value : query.value),
    set: (value: string) => {
      if (browsing.value) filterText.value = value;
      else query.value = value;
    },
  });
  function showView(next: View) {
    tips.close();
    view.value = next;
    filterText.value = '';
    focusSearch();
  }
  function returnToBoard() {
    if (!browsing.value) return;
    showView('board');
    openTab('units');
  }
  async function loadPlan(id: string) {
    if (id === state.value?.active.id || (await edit({ kind: 'load', plan_id: id })))
      returnToBoard();
  }
  async function newPlan() {
    if (await edit({ kind: 'new', name: null })) returnToBoard();
  }

  /** A comp's board as a new plan; Rust places it. A plan that already has its champions and
   * emblems opens instead. */
  async function addComp(
    comp: Pick<StatsComp, 'name'>,
    board: { unit_ids: string[]; bonus_traits?: string[] } | null
  ) {
    if (!board || !state.value || !index.value) return;
    const idx = index.value;
    const known = board.unit_ids.filter((id) => idx.unit(id));
    const bonus_traits = (board.bonus_traits ?? []).filter((id) =>
      idx.emblems.some((e) => e.trait.id === id)
    );
    const same = planWith(state.value.saved, known, bonus_traits, state.value.active.id);
    if (same) {
      await loadPlan(same.id);
      if (state.value.active.id !== same.id) return;
      toast(`Opened “${same.name}”, which has the same board`, 'info');
      focusSearch();
      return;
    }
    const name = comp.name.trim() || null;
    const out = await edit({
      kind: 'add_comp',
      name,
      unit_ids: board.unit_ids,
      bonus_traits,
    });
    if (out?.report?.kind !== 'add_comp') return;
    returnToBoard();
    const r = out.report;
    const parts = [`Added ${comp.name}`];
    if (r.skipped.length) parts.push(`${r.skipped.length} not in this set`);
    toast(parts.join(' · '), 'ok');
    focusSearch();
  }

  /** The champion clicked on the board for the item strip: its plan index, id and hex, so an
   * edit before it in the plan (or a move) keeps the same copy selected. */
  const selected = ref<{ i: number; id: string; hex: Hex | null } | null>(null);
  function select(i: number) {
    if (!statsPack.value) return;
    const u = units.value[i];
    selected.value = !u || selected.value?.i === i ? null : { i, id: u.unit_id, hex: u.hex };
  }
  watch(units, (us) => {
    const s = selected.value;
    if (!s) return;
    const at = (h: Hex | null) => (u: (typeof us)[number]) =>
      u.unit_id === s.id && !!h && !!u.hex && u.hex.row === h.row && u.hex.col === h.col;
    // The same copy where it stood, else the same index (it moved), else any copy.
    let i = us.findIndex(at(s.hex));
    if (i < 0 && us[s.i]?.unit_id === s.id) i = s.i;
    if (i < 0) i = us.findIndex((u) => u.unit_id === s.id);
    selected.value = i < 0 ? null : { i, id: s.id, hex: us[i].hex };
  });
  // Another plan starts with nothing clicked.
  watch(
    () => state.value?.active.id,
    () => {
      selected.value = null;
      pinnedTrait.value = null;
    }
  );
  watch(statsPack, (p) => {
    if (!p) selected.value = null;
    // Don't carry a selection's answers across catalog server changes.
    if (view.value === 'explorer' && (!p || statsOverview.value?.status.kind === 'loading'))
      showView('board');
  });

  /** The emblem whose stats show in the Emblems tab, by item id. */
  const emblemStatsId = ref<string | null>(null);
  const emblemStats = computed(() =>
    emblemStatsId.value
      ? (index.value?.emblems.find((e) => e.item.id === emblemStatsId.value) ?? null)
      : null
  );
  const withStats = computed(() => new Set(statsEmblems.value.keys()));
  /** A trait clicked (the column by the board or the list): its units, or back to everything. */
  function pinTrait(id: string) {
    hoverTrait.value = null;
    pinnedTrait.value = pinnedTrait.value === id ? null : id;
    if (pinnedTrait.value) tab.value = 'units';
    emblemStatsId.value = null;
  }

  const GROUP_KEY = 'buddy.planner.group';
  const savedGroup = ref<RosterGroup>(
    (['cost', 'origin', 'class', 'trait', 'name'] as const).find(
      (g) => g === localStorage.getItem(GROUP_KEY)
    ) ?? 'cost'
  );
  /** The grouping shown: Trait stands for Origin when the catalog tells origins from classes,
   * and Origin or Class for Trait when it doesn't. */
  const group = computed<RosterGroup>(() => {
    const g = savedGroup.value;
    const kinds = index.value?.hasKinds ?? false;
    if (kinds && g === 'trait') return 'origin';
    if (!kinds && (g === 'origin' || g === 'class')) return 'trait';
    return g;
  });
  function setGroup(g: RosterGroup) {
    savedGroup.value = g;
    localStorage.setItem(GROUP_KEY, g);
  }

  const byTrait = computed(() => new Map(tallies.value.map((t) => [t.trait.id, t])));
  /** The team size the plan needs, as the game counts it: Baron Nashor takes two slots. */
  const teamSize = computed(() =>
    units.value.reduce((n, u) => n + (index.value?.slots(u.unit_id) ?? 1), 0)
  );
  const activeCount = computed(() => activeTraits(tallies.value));
  /** The count beside a tab's label: active traits (unique ones left out), or emblems held. */
  function tabCount(t: Tab): number {
    return t === 'traits' ? activeCount.value : t === 'emblems' ? bonus.value.length : 0;
  }
  /** One chip per trait, with all copies together. */
  const heldEmblems = computed(() =>
    (index.value?.emblems ?? []).flatMap((e) => {
      const count = byTrait.value.get(e.trait.id)?.bonus;
      return count ? [{ ...e, count }] : [];
    })
  );

  // -------------------------------------------------------------------------------------------
  // Results

  const {
    query,
    cursor,
    results,
    comps: foundComps,
    bonusMode,
    commit,
    pick: pickResult,
    move,
    jump,
    hover,
  } = useSearch({
    searcher,
    index,
    pinnedTrait,
    plans: computed(() => state.value?.saved ?? []),
    activeId: computed(() => state.value?.active.id ?? ''),
    comps: computed(() => statsPack.value?.comps ?? []),
    add: addUnit,
    addBonus: (id) => adjustBonus(id, true),
    openPlan: (id) => void loadPlan(id),
    openComp: (c) => void addComp(c, pickLineup(c)),
    notify: (text) => toast(text, 'info'),
  });

  // -------------------------------------------------------------------------------------------
  // Edits

  function addUnit(id: string) {
    void edit({ kind: 'add', unit_id: id, hex: null });
  }

  /** Takes one copy of a champion off the plan: the last one added, found when the edit runs,
   * so fast right-clicks each take a copy of this champion and never another unit. */
  function removeUnit(id: string) {
    void edit((s) => {
      const at = s.active.units.map((u) => u.unit_id).lastIndexOf(id);
      return at === -1 ? null : { kind: 'remove', index: at };
    });
  }

  function adjustBonus(traitId: string, add: boolean) {
    void edit((s) =>
      add || s.active.bonus_traits.includes(traitId)
        ? { kind: 'adjust_bonus', trait_id: traitId, add }
        : null
    );
  }

  /** A result clicked: a champion is added, and the query stays so more of what it found can
   * follow; a comp opens. */
  function pick(i: number) {
    pickResult(i);
    focusSearch();
  }

  async function copyCode() {
    const tc = state.value?.team_code;
    if (!tc) return;
    if (tc.kind === 'refused') {
      const why = {
        empty: 'Add units to get a team code',
        too_many: 'A team code holds 10 different units',
        no_id: `No team-code id for ${tc.missing.map((id) => index.value?.unit(id)?.name ?? id).join(', ')}`,
      }[tc.reason];
      return toast(why, 'error');
    }
    try {
      await navigator.clipboard.writeText(tc.code);
      toast('Team code copied · paste it in the game’s planner', 'ok');
    } catch {
      toast(tc.code, 'info');
    }
  }

  let taking = false;
  /** A snapshot is taking a moment: the board is still changing. */
  const reading = ref(false);
  /** The board the player has in the game becomes the plan "My board". */
  async function takeSnapshot() {
    if (taking) return;
    taking = true;
    const slow = setTimeout(() => (reading.value = true), 150);
    const out = await snapshot();
    clearTimeout(slow);
    taking = reading.value = false;
    if (out) {
      const parts = [`Copied ${out.added} ${out.added === 1 ? 'unit' : 'units'}`];
      if (out.round) parts[0] += ` from ${out.round}`;
      if (out.unread) parts.push(`${out.unread} couldn’t be read`);
      if (out.extra)
        parts.push(`${out.extra} extra ${out.extra === 1 ? 'copy' : 'copies'} left out`);
      if (out.changing) parts.push('board was still changing');
      toast(parts.join(' · '), out.unread || out.changing ? 'info' : 'ok');
    }
    focusSearch();
  }

  async function importCode(text: string) {
    const out = await edit({ kind: 'import', code: text, name: null });
    if (out?.report?.kind !== 'import') return;
    const r = out.report;
    returnToBoard();
    const parts = [`Imported ${r.added.length} ${r.added.length === 1 ? 'unit' : 'units'}`];
    if (r.unknown_ids.length) parts.push(`${r.unknown_ids.length} unknown skipped`);
    if (r.set === 'None') parts.push('PBE code');
    toast(parts.join(' · '), 'ok');
  }

  // -------------------------------------------------------------------------------------------
  // Naming (Ctrl+S)

  const nameDraft = ref('');
  async function startSaveAs() {
    naming.value = true;
    const { name, saved } = state.value?.active ?? { name: 'Plan', saved: false };
    // One already saved is copied; one that isn't takes the name itself.
    nameDraft.value = !saved || name.endsWith(' copy') ? name : `${name} copy`;
    await nextTick();
    nameInput.value?.select();
  }
  async function finishNaming(save: boolean) {
    const name = nameDraft.value.trim();
    naming.value = false;
    if (save && name) {
      const out = await edit({ kind: 'save_as', name });
      if (out) {
        returnToBoard();
        toast(`Saved as “${name}”`, 'ok');
      }
    }
    focusSearch();
  }

  /** The board's bar renamed the plan. */
  function renamePlan(name: string) {
    const active = state.value?.active;
    if (active) void edit({ kind: 'rename', plan_id: active.id, name });
  }

  // -------------------------------------------------------------------------------------------
  // Keyboard

  function focusSearch(selectAll = false) {
    void nextTick(() => {
      search.value?.focus();
      if (selectAll) search.value?.select();
    });
  }

  /** The keys that work everywhere; the rest go to the screen that's up. */
  function onKey(e: KeyboardEvent) {
    if (naming.value || props.paused) return;
    const t = e.target as HTMLElement | null;
    if (t && t !== search.value && t.closest('input, textarea')) return;
    if (t !== search.value) search.value?.focus();
    const ctrl = e.ctrlKey || e.metaKey;
    if (ctrl && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      if (!e.repeat && state.value) showView(view.value === 'comps' ? 'board' : 'comps');
      return;
    }

    if (ctrl && e.key.toLowerCase() === 'e' && statsPack.value && state.value) {
      e.preventDefault();
      if (!e.repeat) showView(view.value === 'explorer' ? 'board' : 'explorer');
      return;
    }
    if (ctrl && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void startSaveAs();
      return;
    }
    if (browsing.value) onBrowseKey(e);
    else onBoardKey(e);
  }

  /** Comps and Explorer: their lists. */
  function onBrowseKey(e: KeyboardEvent) {
    switch (e.key) {
      case 'Tab':
        e.preventDefault();
        currentList.value?.switchList();
        break;
      case 'ArrowUp':
      case 'ArrowDown':
        e.preventDefault();
        currentList.value?.move(e.key === 'ArrowDown' ? 1 : -1);
        break;
      case 'Enter':
        e.preventDefault();
        if (!e.repeat) currentList.value?.commit();
        break;
      case 'Backspace':
        // Not on key repeat: holding it to clear the search mustn't go on into what is held.
        if (view.value === 'explorer' && !filterText.value && !e.repeat) {
          e.preventDefault();
          explorer.value?.dropLast();
        }
        break;
      case 'Escape':
        e.preventDefault();
        if (filterText.value) filterText.value = '';
        else showView('board');
        break;
    }
  }

  /** The planner: its search results and the board. */
  function onBoardKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      if (state.value?.can_undo) void edit({ kind: 'undo' });
      else toast('Nothing to undo', 'info');
      return;
    }
    switch (e.key) {
      case 'ArrowDown':
      case 'ArrowUp':
        e.preventDefault();
        move(e.key === 'ArrowDown' ? 1 : -1);
        break;
      case 'Enter':
        e.preventDefault();
        if (!e.repeat) commit(e.shiftKey);
        break;
      case 'Tab':
        // With nothing searched, Tab moves through the controls as usual.
        if (results.value.mode === 'roster') break;
        e.preventDefault();
        jump(e.shiftKey ? -1 : 1);
        break;
      case 'Backspace':
        // Not on key repeat: holding Backspace to clear the query mustn't go on into the board.
        if (!query.value && !e.repeat && units.value.length) {
          e.preventDefault();
          // Worked out when it runs, so held or quick presses each take the then-last unit.
          void edit((s) => {
            const last = s.active.units.length - 1;
            return last < 0 ? null : { kind: 'remove', index: last };
          });
        }
        break;
      case 'Escape':
        e.preventDefault();
        if (query.value) query.value = '';
        else if (pinnedTrait.value) pinnedTrait.value = null;
        else if (selected.value) selected.value = null;
        else if (emblemStats.value && statsPack.value && shownTab.value === 'emblems')
          emblemStatsId.value = null;
        else void props.bridge.close();
        break;
    }
  }

  function onPaste(e: ClipboardEvent) {
    const text = e.clipboardData?.getData('text') ?? '';
    if (looksLikeTeamCode(text)) {
      e.preventDefault();
      void importCode(text);
    }
  }

  /** Clicks anywhere but a text field leave the keyboard in the search box. While another field
   * is being typed in (Save as, a plan's rename), a click elsewhere blurs it, which ends it. */
  function keepFocus(e: MouseEvent) {
    const t = e.target as HTMLElement;
    const typing = document.activeElement?.closest('input, textarea');
    if (typing && typing !== search.value) return;
    if (!t.closest('input, textarea')) e.preventDefault();
  }

  watch(
    () => props.paused,
    (p) => !p && focusSearch()
  );

  onMounted(() => {
    window.addEventListener('keydown', onKey);
    focusSearch(true);
    // Each opening starts a fresh search: a query kept by clicks doesn't outlive the panel.
    void keep(
      props.bridge.onOpened(() => {
        if (browsing.value) showView('board');
        query.value = '';
        focusSearch();
      })
    );
  });
  onBeforeUnmount(() => {
    window.removeEventListener('keydown', onKey);
  });

  // -------------------------------------------------------------------------------------------
  // Display helpers

  const placeholder = computed(() => {
    if (view.value === 'explorer') return 'Hold a component, item, emblem or champion';
    if (view.value === 'comps') return 'Search comps, champions, or traits';
    return 'Search units, comps, traits, cost, or @ emblem';
  });
  const pinnedName = computed(() =>
    pinnedTrait.value ? (index.value?.trait(pinnedTrait.value)?.name ?? null) : null
  );

  const codeOk = computed(() => state.value?.team_code.kind === 'ok');
  const { banner, dismiss, unsaved } = useStorageNotice(state);

  function onPlace(i: number, hex: Hex) {
    void edit({ kind: 'place', index: i, hex });
  }

  /** A champion dragged onto the board: added at that hex (units there step aside). Like a
   * click on a search row, it keeps the search. */
  function dropUnit(id: string, hex: Hex) {
    void edit({ kind: 'add', unit_id: id, hex });
    focusSearch();
  }
</script>

<template>
  <div class="planner" :class="{ browsing }" @mousedown="keepFocus">
    <!-- Header: the search box leads. -->
    <header class="head" @mousedown="onHeadDown">
      <button
        class="tool comps-toggle"
        :disabled="!state"
        :title="browsing ? 'Back to board (Esc)' : `Comps (${CTRL}+K)`"
        @click="showView(browsing ? 'board' : 'comps')"
      >
        <Glyph :name="browsing ? 'back' : 'comps'" />
        <span>{{ browsing ? 'Back to board' : 'Comps' }}</span>
      </button>
      <button
        v-if="!browsing && statsPack && state"
        class="tool comps-toggle explorer-toggle"
        :title="`The strongest comps for the items you have (${CTRL}+E)`"
        @click="showView('explorer')"
      >
        <Glyph name="explorer" />
        <span>Explorer</span>
      </button>
      <div v-if="browsing && state" class="active-comp">
        Active <b :title="state.active.name">{{ state.active.name }}</b>
      </div>
      <div class="search" :class="{ bonus: !browsing && bonusMode, naming: naming }">
        <template v-if="naming">
          <span class="search-label">Save as</span>
          <input
            ref="nameInput"
            v-model="nameDraft"
            class="search-input"
            :maxlength="MAX_NAME_CHARS"
            spellcheck="false"
            @keydown.enter.prevent="finishNaming(true)"
            @keydown.esc.prevent="finishNaming(false)"
            @blur="naming && finishNaming(false)"
          />
          <span class="search-hint"><kbd>↵</kbd> save · <kbd>Esc</kbd> cancel</span>
        </template>
        <template v-else>
          <svg class="search-icon" viewBox="0 0 20 20" width="15" height="15" aria-hidden="true">
            <circle cx="8.5" cy="8.5" r="5.5" fill="none" stroke="currentColor" stroke-width="2" />
            <path d="m13 13 4 4" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
          </svg>
          <span v-if="!browsing && bonusMode" class="mode-chip">Emblems</span>
          <input
            ref="search"
            v-model="searchText"
            class="search-input"
            :placeholder="placeholder"
            spellcheck="false"
            autocomplete="off"
            @paste="onPaste"
          />
          <button
            v-if="searchText"
            class="dismiss"
            title="Clear the search (Esc)"
            aria-label="Clear the search"
            @click="searchText = ''"
          >
            ×
          </button>
          <span v-if="!browsing && pinnedName" class="sel-chip trait-chip">
            {{ pinnedName }}
            <button
              class="dismiss"
              title="Show every champion (Esc)"
              aria-label="Clear the trait"
              @click="pinnedTrait = null"
            >
              ×
            </button>
          </span>
        </template>
      </div>
      <div class="head-actions">
        <span v-if="notice" class="status-chip" :title="notice">{{ notice }}</span>
        <span v-if="unsaved" class="unsaved" :title="unsaved">not saved</span>
        <slot name="header-actions" />
        <slot name="settings" />

        <button class="tool close" title="Close (Esc)" aria-label="Close" @click="bridge.close()">
          <Glyph name="close" />
        </button>
      </div>
    </header>

    <div v-if="banner" class="banner" role="status">
      <span class="banner-text" :title="banner">{{ banner }}</span>
      <button class="dismiss" title="Dismiss" aria-label="Dismiss" @click="dismiss">×</button>
    </div>

    <div v-if="loadError" class="load-error">Couldn't load the planner: {{ loadError }}</div>

    <template v-else-if="index && state">
      <!-- Kept while it's away, with what is held. -->
      <KeepAlive>
        <BoardExplorer
          v-if="view === 'explorer'"
          ref="explorer"
          :index="index"
          :plan="state.active"
          :bridge="bridge"
          :comps="statsComps"
          :boards="statsPack?.explorer_boards ?? null"
          :query="filterText"
          @add="addComp"
          @clear-search="filterText = ''"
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
          :active-id="state.active.id"
          :overview="statsOverview"
          :query="filterText"
          @load="loadPlan"
          @create="newPlan"
          @add="addComp"
          @rename="(id, name) => edit({ kind: 'rename', plan_id: id, name })"
          @remove="(id) => edit({ kind: 'delete', plan_id: id })"
          @focus-search="focusSearch()"
        />
      </KeepAlive>
      <aside class="browser">
        <nav class="btabs" role="tablist">
          <button
            v-for="[t, label] in tabs"
            :key="t"
            role="tab"
            :class="{ on: shownTab === t }"
            :aria-selected="shownTab === t"
            @click="openTab(t)"
          >
            <!-- The count hangs off the label's end, so the label is centred with or without one. -->
            <span class="btab-label">
              {{ label }}
              <span v-if="tabCount(t)" class="btab-count">{{ tabCount(t) }}</span>
            </span>
          </button>
        </nav>
        <ResultList
          v-if="shownTab === 'units'"
          class="browser-body"
          :index="index"
          :mode="results.mode"
          :units="results.units"
          :traits="results.traits"
          :comps="foundComps"
          :cursor="cursor"
          :in-plan="inPlan"
          :unlockable="unlockable"
          :plan-id="state.active.id"
          :note="results.note"
          :group="group"
          :by-trait="byTrait"
          @remove-emblem="(id) => adjustBonus(id, false)"
          @pick="pick"
          @add-unit="addUnit"
          @drop-unit="dropUnit"
          @remove-unit="removeUnit"
          @group="setGroup"
          @hover="hover"
        />
        <div v-else-if="shownTab === 'emblems'" class="browser-body scroll">
          <EmblemStats
            v-if="emblemStats && statsPack"
            :index="index"
            :emblem="emblemStats"
            :stats="statsEmblems.get(emblemStats.item.id)"
            :comps="statsComps"
            :held="byTrait.get(emblemStats.trait.id)?.bonus ?? 0"
            @back="emblemStatsId = null"
            @adjust="adjustBonus"
            @add-comp="(c) => addComp(c, pickLineup(c))"
            @add-unit="addUnit"
          />
          <EmblemGrid
            v-else
            :index="index"
            :by-trait="byTrait"
            :with-stats="withStats"
            @hover="(id) => (hoverTrait = id)"
            @adjust="adjustBonus"
            @stats="(id) => (emblemStatsId = id)"
          />
        </div>
        <div v-else class="browser-body scroll">
          <CollabBar
            v-if="collab"
            :status="collab"
            :index="index"
            @pick="(g) => void pickCollab(g).catch((e) => toast(errorText(e), 'error'))"
          />
          <TraitList
            :index="index"
            :tallies="tallies"
            :pinned="pinnedTrait"
            @hover="(id) => (hoverTrait = id)"
            @pin="pinTrait"
          />
        </div>
      </aside>

      <section class="board-area">
        <!-- The board's own bar: the plan's name, then what acts on it. -->
        <BoardBar
          :name="state.active.name"
          :saved="state.active.saved"
          :board="board"
          :reading="reading"
          :can-undo="state.can_undo"
          :can-clear="!!units.length || !!bonus.length"
          :code-ok="codeOk"
          @rename="renamePlan"
          @done="focusSearch()"
          @snapshot="takeSnapshot"
          @undo="edit({ kind: 'undo' })"
          @clear="edit({ kind: 'clear' })"
          @copy="copyCode"
        />
        <div class="board-row">
          <TraitColumn
            :tallies="tallies"
            :pinned="pinnedTrait"
            @hover="(id) => (hoverTrait = id)"
            @pin="pinTrait"
          />
          <div class="board-col">
            <HexBoard
              :index="index"
              :units="units"
              :summons="state.active.summons"
              :highlight="highlight"
              @place="onPlace"
              @swap="(a, b) => edit({ kind: 'swap', a, b })"
              @place-summon="(i, hex) => edit({ kind: 'place_summon', index: i, hex })"
              @remove="(i) => edit({ kind: 'remove', index: i })"
              @select="select"
              :unlockable="unlockable"
              :tallies="tallies"
              :selected="statsPack ? (selected?.i ?? null) : undefined"
              :done="done"
              @resume="(id) => void setDone(id, false).catch((e) => toast(errorText(e), 'error'))"
            />
            <BoardFooter
              :emblems="heldEmblems"
              :team-size="teamSize"
              :active-traits="activeCount"
              @adjust="adjustBonus"
            />
            <ItemStrip
              v-if="statsPack"
              :index="index"
              :bridge="bridge"
              :unit-id="selected?.id ?? null"
              :has-units="!!units.length"
              :items="statsPack.items"
              @close="selected = null"
            />
          </div>
        </div>
      </section>
    </template>

    <div v-else class="loading">
      <span class="spinner" />
    </div>

    <Transition name="toast">
      <div v-if="note" :key="note.n" class="toast" :class="note.kind">{{ note.text }}</div>
    </Transition>

    <!-- The hover tooltip of a trait or a champion (tips.ts). -->
    <TipLayer
      v-if="index"
      :index="index"
      :text="text"
      :tallies="tallies"
      :in-plan="inPlan"
      :bridge="bridge"
      @add="addUnit"
      @remove="removeUnit"
    />

    <!-- A champion being dragged from the roster onto the board. -->
    <DragGhost v-if="index" :index="index" />
  </div>
</template>

<style scoped>
  .planner {
    --surface: linear-gradient(180deg, #19202c, #0d121a 70%);
    --raised: rgba(255, 255, 255, 0.03);
    --line: rgba(200, 170, 110, 0.15);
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
    grid-template-rows: 60px minmax(0, 1fr);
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

  .head {
    grid-area: head;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 14px 0 16px;
    border-bottom: 1px solid var(--line);
    background: linear-gradient(180deg, rgba(40, 49, 64, 0.7), rgba(26, 33, 44, 0.4));
  }

  /* A hextech field: two corners cut, a dark-gold edge that brightens on focus. The clip would
     cut a CSS border off at the corners, so the edge is a 1px ring drawn along the cut. */
  .search {
    --edge: color-mix(in srgb, var(--gold-dark) 75%, transparent);
    position: relative;
    flex: 0 1 560px;
    display: flex;
    align-items: center;
    gap: 9px;
    height: 40px;
    min-width: 0;
    padding: 0 13px;
    border: 0;
    border-radius: 0;
    background: rgba(4, 7, 11, 0.55);
    clip-path: polygon(9px 0, 100% 0, 100% calc(100% - 9px), calc(100% - 9px) 100%, 0 100%, 0 9px);
  }

  /* The outline, then the same shape 1px in (a 45° cut moves √2 px along each edge). */
  .search::after {
    content: '';
    position: absolute;
    inset: 0;
    pointer-events: none;
    background: var(--edge);
    clip-path: polygon(
      evenodd,
      9px 0,
      100% 0,
      100% calc(100% - 9px),
      calc(100% - 9px) 100%,
      0 100%,
      0 9px,
      9px 0,
      9.41px 1px,
      calc(100% - 1px) 1px,
      calc(100% - 1px) calc(100% - 9.41px),
      calc(100% - 9.41px) calc(100% - 1px),
      1px calc(100% - 1px),
      1px 9.41px,
      9.41px 1px
    );
    transition: background 90ms;
  }

  .search:focus-within {
    --edge: var(--accent);
  }

  .search.bonus:focus-within {
    --edge: rgba(240, 184, 107, 0.8);
  }

  .search-icon {
    flex: none;
    color: var(--faint);
  }

  .search-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    outline: none;
    background: transparent;
    font-size: var(--fs-body);
    font-weight: 500;
    user-select: text;
  }

  .search-input::placeholder {
    color: var(--faint);
    font-weight: 400;
  }

  .search-label {
    flex: none;
    padding: 1px 7px;
    border-radius: 2px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: var(--fs-caption);
    font-weight: 700;
  }

  .search-hint {
    flex: none;
    font-size: var(--fs-caption);
    color: var(--muted);
  }

  .mode-chip {
    flex: none;
    padding: 1px 6px;
    border-radius: 2px;
    background: rgba(240, 184, 107, 0.16);
    color: #f0b86b;
    font-size: var(--fs-caption);
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .sel-chip {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    padding: 0 8px 0 2px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    color: var(--accent);
    font-size: var(--fs-small);
    font-weight: 600;
  }

  .trait-chip {
    padding: 0 2px 0 8px;
  }

  .dismiss {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: 2px;
    background: transparent;
    color: var(--faint);
    font-size: var(--fs-body);
    line-height: 1;
    cursor: pointer;
  }

  .dismiss:hover {
    background: rgba(255, 255, 255, 0.08);
    color: var(--text);
  }

  .sel-chip .dismiss {
    color: inherit;
    opacity: 0.7;
  }

  .sel-chip .dismiss:hover {
    opacity: 1;
  }

  .status-chip {
    max-width: 220px;
    padding: 3px 8px;
    border: 1px solid rgba(251, 191, 36, 0.35);
    border-radius: 2px;
    background: rgba(251, 191, 36, 0.1);
    color: var(--mid);
    font-size: var(--fs-caption);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .banner {
    position: absolute;
    top: 60px;
    left: 0;
    right: 0;
    z-index: 25;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 30px;
    padding: 0 12px 0 16px;
    border-bottom: 1px solid rgba(251, 191, 36, 0.3);
    background: #2a2210;
    color: #fcd98a;
    font-size: var(--fs-small);
  }

  .banner-text {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .banner .dismiss {
    color: inherit;
  }

  .head-actions {
    flex: none;
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .board-area {
    grid-area: board;
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    min-height: 0;
    /* As much clear of the window's gold frame on the right as of the divider on the left. */
    padding: 14px 24px 14px 18px;
  }

  .unsaved {
    font-size: var(--fs-caption);
    padding: 0 6px;
    border-radius: 2px;
    background: rgba(251, 191, 36, 0.13);
    color: var(--mid);
  }

  /* Keep the board mounted and sized so Back preserves its item strip and scroll position. */
  .browsing .browser,
  .browsing .board-area {
    visibility: hidden;
  }
  button.comps-toggle {
    width: auto;
    gap: 8px;
    padding: 0 16px;
    color: var(--gold-bright);
  }
  .active-comp {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: var(--fs-small);
    white-space: nowrap;
    min-width: 0;
  }
  .active-comp b {
    color: var(--text);
    max-width: 160px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Header buttons stand as tall as the search box. The slotted Settings button is the panel's. */
  .head :deep(button.tool) {
    height: 40px;
  }

  .head-actions :deep(button.tool) {
    width: 40px;
  }

  .head-actions :deep(button.tool svg) {
    width: 22px;
    height: 22px;
  }

  /* The browser: Champions / Traits / Emblems */
  .browser {
    grid-area: browser;
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 10px 12px 0 14px;
    border-right: 1px solid var(--line);
    background: rgba(5, 9, 14, 0.45);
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

  /* The plan's traits in a column beside the board (TraitColumn.vue), then the board. */
  .board-row {
    flex: 1;
    display: flex;
    gap: 8px;
    min-height: 0;
  }

  .board-col {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  kbd {
    font-family: inherit;
    font-size: var(--fs-caption);
    font-weight: 600;
    padding: 0 4px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.07);
    color: var(--muted);
  }

  .toast {
    position: absolute;
    left: 50%;
    bottom: 14px;
    z-index: 20;
    max-width: 90%;
    padding: 9px 16px;
    border-radius: 2px;
    background: var(--panel-3);
    border: 1px solid rgba(255, 255, 255, 0.1);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.5);
    font-size: var(--fs-small);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transform: translateX(-50%);
    pointer-events: none;
  }

  .toast.ok {
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    color: var(--accent);
  }

  .toast.error {
    border-color: rgba(248, 113, 113, 0.45);
    color: #fca5a5;
  }

  .toast-enter-active,
  .toast-leave-active {
    transition:
      opacity 110ms,
      transform 110ms;
  }

  .toast-enter-from,
  .toast-leave-to {
    opacity: 0;
    transform: translate(-50%, 6px);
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
