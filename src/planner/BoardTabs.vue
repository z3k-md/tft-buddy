<script setup lang="ts">
  // The boards open in tabs, each with its flag, its name and its ×. A right-click on any of them, or
  // the ▾ on the one that's up, opens what's done with that board as a whole (BoardMenu.vue). The
  // flag keeps the board's colour and is filled while the shop marks the board; a click lights it or
  // puts it out. A tab is as wide as its name needs; when they don't all fit they narrow to a least
  // width, then scroll. A comp tried on the
  // board has a tab of its own meanwhile.
  import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
  import BoardMenu from './BoardMenu.vue';
  import type { OpenBoard } from './boardTabs';
  import Glyph from './Glyph.vue';
  import NameField from './NameField.vue';
  import { renamed } from './plans';
  import { MAX_TABS } from './types';
  import type { PlanActions } from './usePlanActions';
  import { clientRect, cssZoom } from './zoom';
  import { CTRL } from '../platform';

  const props = defineProps<{
    boards: OpenBoard[];
    /** The comp tried on the board, by name. */
    trying: string | null;
    actions: PlanActions;
  }>();
  const emit = defineEmits<{
    /** Back from the comp tried to the boards. */
    back: [];
    /** The search box can have the keyboard back. */
    focusSearch: [];
  }>();
  /** The board being named. */
  const naming = defineModel<string | null>('naming', { required: true });
  const { edit, loadPlan, newPlan } = props.actions;

  const full = computed(() => props.boards.length >= MAX_TABS);
  const up = (b: OpenBoard) => b.active && props.trying === null;

  function open({ plan_id }: OpenBoard) {
    emit('back');
    void loadPlan(plan_id);
  }
  function add() {
    emit('back');
    void newPlan();
  }

  function rename(board: OpenBoard, typed: string | null, entered: boolean) {
    naming.value = null;
    const name = typed !== null && renamed(board, typed, entered);
    if (name) void edit({ kind: 'rename', plan_id: board.plan_id, name });
    emit('focusSearch');
  }

  /** The board that would be lost, whose × was clicked once. */
  const closing = ref<string | null>(null);
  let forget = 0;
  function letGo() {
    clearTimeout(forget);
    closing.value = null;
  }
  onBeforeUnmount(letGo);
  /** The last board, with nothing on it, has nothing to close. */
  const closes = (b: OpenBoard) => props.boards.length > 1 || b.loses || b.saved;
  function close(b: OpenBoard) {
    if (!closes(b)) return;
    const sure = !b.loses || closing.value === b.plan_id;
    letGo();
    if (sure) return void edit({ kind: 'close', plan_id: b.plan_id });
    closing.value = b.plan_id;
    forget = window.setTimeout(letGo, 2500);
  }

  const sureTitle = (b: OpenBoard) =>
    b.empty ? 'Cleared: click again to delete' : 'Not saved: click again to close';

  const lit = computed(() => props.boards.filter((b) => b.lit).length);
  function flagTitle(b: OpenBoard) {
    if (!b.lit) return 'Highlight in the shop too';
    return lit.value > 1 ? 'Stop highlighting in the shop' : 'Highlighted in the shop';
  }

  // ---- The menu -------------------------------------------------------------------------------

  const strip = ref<HTMLElement | null>(null);
  /** The board whose menu is open, its ▾ if it has one, and how far along the strip its tab starts.
   * The menu is outside the tabs, which clip what they scroll. */
  const menu = shallowRef<{ id: string; toggle: Element | null; left: number } | null>(null);
  const asked = computed(() => props.boards.find((b) => b.plan_id === menu.value?.id));
  function openMenu(b: OpenBoard, e: MouseEvent) {
    const tab = (e.currentTarget as Element).closest('.tab');
    if (!strip.value || !tab) return;
    const along = clientRect(tab).left - clientRect(strip.value).left;
    const left = Math.max(0, along / cssZoom(strip.value));
    menu.value = { id: b.plan_id, toggle: tab.querySelector('.more'), left };
  }
  function toggleMenu(b: OpenBoard, e: MouseEvent) {
    if (menu.value) menu.value = null;
    else openMenu(b, e);
  }
  watch(naming, () => (menu.value = null));

  // ---- Scrolling ------------------------------------------------------------------------------

  const row = ref<HTMLElement | null>(null);
  /** Which ends have more tabs past them: they fade. */
  const more = ref({ left: false, right: false });
  function measure() {
    menu.value = null;
    const e = row.value;
    if (!e) return;
    const left = e.scrollLeft > 1;
    const right = e.scrollLeft + e.clientWidth < e.scrollWidth - 1;
    more.value = { left, right };
  }
  /** The wheel goes along the tabs. */
  function wheel(e: WheelEvent) {
    if (row.value) row.value.scrollLeft += e.deltaY || e.deltaX;
  }
  /** Brings the tab that's up into view. */
  async function show() {
    await nextTick();
    row.value?.querySelector('.on')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    measure();
  }
  watch(() => [props.trying, ...props.boards.map((b) => b.plan_id + b.active)].join(), show);
  let observer: ResizeObserver | null = null;
  onMounted(() => {
    observer = new ResizeObserver(measure);
    if (row.value) observer.observe(row.value);
    void show();
  });
  onBeforeUnmount(() => observer?.disconnect());
</script>

<template>
  <div ref="strip" class="strip">
    <div
      ref="row"
      class="tabs"
      :class="more"
      role="tablist"
      aria-label="Boards"
      @scroll.passive="measure"
      @wheel.prevent="wheel"
    >
      <div
        v-for="b in boards"
        :key="b.plan_id"
        class="tab"
        :class="{ on: up(b), asked: b === asked }"
        :style="{ '--flag': `var(--flag-${b.color})` }"
        @auxclick.middle="close(b)"
        @mouseleave="letGo"
        @contextmenu.prevent="openMenu(b, $event)"
      >
        <button
          class="flag"
          :class="{ lit: b.lit }"
          :aria-pressed="b.lit"
          :title="flagTitle(b)"
          :aria-label="`Highlight ${b.name} in the shop`"
          @click="edit({ kind: 'light', plan_id: b.plan_id, on: !b.lit })"
        >
          <!-- As the shop's: a pennant. -->
          <svg viewBox="0 0 12 16" aria-hidden="true"><path d="M1 1h10v13.4l-5-3.6-5 3.6z" /></svg>
        </button>
        <NameField
          v-if="naming === b.plan_id"
          class="field"
          aria-label="Board name"
          :name="b.name"
          @contextmenu.stop
          @end="(typed, entered) => rename(b, typed, entered)"
        />
        <template v-else>
          <button
            class="name"
            role="tab"
            :aria-selected="up(b)"
            :title="b.name"
            @click="open(b)"
            @dblclick="naming = b.plan_id"
          >
            <span>{{ b.name }}</span>
          </button>
          <button
            v-if="up(b) && closing !== b.plan_id"
            class="more"
            :class="{ on: b === asked }"
            aria-haspopup="menu"
            :aria-expanded="b === asked"
            title="Save, duplicate, copy team code"
            aria-label="Board menu"
            @click="toggleMenu(b, $event)"
          >
            <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1.5 3.2 5 6.8l3.5-3.6" /></svg>
          </button>
          <button
            v-if="closes(b)"
            class="close"
            :class="{ sure: closing === b.plan_id }"
            :title="closing === b.plan_id ? sureTitle(b) : 'Close'"
            :aria-label="`Close ${b.name}`"
            @click="close(b)"
          >
            <template v-if="closing === b.plan_id">Close?</template>
            <Glyph v-else name="close" />
          </button>
        </template>
      </div>
      <div v-if="trying !== null" class="tab on trying">
        <span class="name" role="tab" aria-selected="true" :title="trying"
          ><span>{{ trying }}</span></span
        >
        <button class="close" title="Back (Esc)" aria-label="Back" @click="emit('back')">
          <Glyph name="close" />
        </button>
      </div>
    </div>
    <button
      class="add"
      :disabled="full"
      :title="full ? `${MAX_TABS} boards at most` : `New board (${CTRL}+T)`"
      aria-label="New board"
      @click="add"
    >
      <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M6 1v10M1 6h10" /></svg>
    </button>
    <BoardMenu
      v-if="menu && asked"
      :key="asked.plan_id"
      :board="asked"
      :open="boards.length"
      :actions="actions"
      :left="menu.left"
      :toggle="menu.toggle"
      @name="naming = asked.plan_id"
      @close="menu = null"
    />
  </div>
</template>

<style scoped>
  .strip {
    position: relative;
    flex: none;
    display: flex;
    align-items: center;
    min-width: 0;
    height: var(--ctl-lg);
    /* The line the tabs stand on. The one that's up covers it. */
    box-shadow: inset 0 -1px var(--line);
  }

  .tabs {
    --fade: 28px;
    flex: 0 1 auto;
    display: flex;
    gap: 2px;
    min-width: 0;
    height: 100%;
    overflow-x: auto;
    /* A tab brought into view stands clear of the fade. */
    scroll-padding-inline: var(--fade);
    scrollbar-width: none;
  }

  .tabs::-webkit-scrollbar {
    display: none;
  }

  .tabs.left {
    mask-image: linear-gradient(90deg, transparent, #000 var(--fade));
  }

  .tabs.right {
    mask-image: linear-gradient(270deg, transparent, #000 var(--fade));
  }

  .tabs.left.right {
    mask-image: linear-gradient(
      90deg,
      transparent,
      #000 var(--fade) calc(100% - var(--fade)),
      transparent
    );
  }

  .tab {
    flex: 0 1 auto;
    display: flex;
    align-items: center;
    min-width: 116px;
    max-width: 340px;
    /* Its buttons stand as far from its end as from its top. The line it stands on isn't its own. */
    padding: 0 6px 1px 4px;
    border: 1px solid transparent;
    border-bottom: 0;
    color: var(--muted);
  }

  .tab:hover,
  .tab.asked {
    background: var(--hover);
    color: var(--text);
  }

  .tab.on {
    border-color: var(--gold-line);
    background: #121924;
    color: var(--text);
  }

  /* Room for its ▾ when five share the row. */
  .tab.on:not(.trying) {
    min-width: 140px;
  }

  /* Room for the ▾ it has while it's up, so no tab moves as another comes up. The first to go when
     the row is full. */
  .tab:not(.on)::after {
    content: '';
    flex: 0 9999 auto;
    width: 22px;
  }

  .trying {
    padding-left: 12px;
    font-style: italic;
  }

  button {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  .name {
    flex: 1 1 auto;
    display: block;
    align-self: stretch;
    min-width: 0;
    /* Its capitals, not its line, are level with the icons. */
    padding-bottom: 2px;
    font-size: var(--fs-small);
    font-weight: 600;
    line-height: calc(var(--ctl-lg) - 4px);
    text-align: left;
    white-space: nowrap;
  }

  /* A long name fades out: an ellipsis takes the room of two letters. One that fits ends before
     the fade. */
  .name span {
    display: block;
    overflow: hidden;
    padding-right: 8px;
    mask-image: linear-gradient(270deg, transparent, #000 8px);
  }

  .field {
    flex: 1;
    min-width: 0;
    height: 26px;
    padding: 0 4px;
    border: 1px solid var(--accent);
    border-radius: 2px;
    background: rgba(4, 7, 11, 0.55);
    color: var(--text);
    font-size: var(--fs-small);
    font-weight: 600;
    outline: none;
  }

  .field::selection {
    background: color-mix(in srgb, var(--accent) 45%, transparent);
    color: #fff;
  }

  .flag {
    align-self: stretch;
    width: 24px;
  }

  .flag svg {
    width: 12px;
    height: 16px;
    fill: transparent;
    stroke: var(--flag);
    stroke-width: 1.5;
    stroke-linejoin: round;
  }

  .flag:hover svg {
    fill: color-mix(in srgb, var(--flag) 40%, transparent);
  }

  .flag.lit svg {
    fill: var(--flag);
  }

  .more,
  .close {
    width: 22px;
    height: 22px;
    border-radius: var(--radius);
  }

  .more {
    color: var(--accent);
  }

  .more:hover,
  .more.on {
    background: var(--accent-dim);
    color: var(--gold-bright);
  }

  .more svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .close {
    /* After that room. */
    order: 1;
    margin-left: 2px;
    color: var(--faint);
  }

  .close:hover {
    background: var(--outline);
    color: var(--text);
  }

  .close svg {
    width: 14px;
    height: 14px;
  }

  /* As a saved board's Delete? under Comps. */
  .close.sure {
    width: auto;
    padding: 0 7px;
    background: #4a2529;
    color: #ffaaa5;
    font-size: var(--fs-caption);
  }

  .add {
    width: 28px;
    height: 28px;
    margin-left: 2px;
    color: var(--muted);
  }

  .add:hover:not(:disabled) {
    color: var(--gold-bright);
  }

  .add svg {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
  }
</style>
