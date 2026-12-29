<script setup lang="ts">
  // The boards open in tabs. Each has a star that names it, which saves it, and a flag: the shop
  // marks the boards whose flags are lit, in their colours once two are. A click on a flag lights
  // it or puts it out, a right-click gives it the next colour. A comp tried on the board has a tab
  // of its own meanwhile.
  import { computed, onBeforeUnmount, ref } from 'vue';
  import { nextColor, type OpenBoard } from './boardTabs';
  import Glyph from './Glyph.vue';
  import NameField from './NameField.vue';
  import { renamed } from './plans';
  import type { PlanActions } from './usePlanActions';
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
  const { edit, loadPlan, newPlan } = props.actions;

  /** Two are lit, so their colours tell them apart. */
  const colored = computed(() => props.boards.filter((b) => b.lit).length > 1);
  const active = computed(() => props.boards.find((b) => b.active));

  function open({ plan_id }: OpenBoard) {
    emit('back');
    void loadPlan(plan_id);
  }

  const naming = ref<string | null>(null);
  function rename(board: OpenBoard, typed: string | null, entered: boolean) {
    naming.value = null;
    const name = typed !== null && renamed(board, typed, entered);
    if (name) void edit({ kind: 'rename', plan_id: board.plan_id, name });
    emit('focusSearch');
  }

  /** The unsaved board whose × was clicked once. */
  const closing = ref<string | null>(null);
  let forget = 0;
  onBeforeUnmount(() => clearTimeout(forget));
  function close({ plan_id, loses }: OpenBoard) {
    clearTimeout(forget);
    if (loses && closing.value !== plan_id) {
      closing.value = plan_id;
      forget = window.setTimeout(() => (closing.value = null), 2500);
      return;
    }
    closing.value = null;
    void edit({ kind: 'close', plan_id });
  }

  function light({ plan_id, lit }: OpenBoard) {
    void edit({ kind: 'light', plan_id, on: !lit });
  }
  function paint({ plan_id, color }: OpenBoard) {
    void edit({ kind: 'paint', plan_id, color: nextColor(color) });
  }
</script>

<template>
  <div class="tabs" role="tablist" aria-label="Boards">
    <div
      v-for="b in boards"
      :key="b.plan_id"
      class="tab"
      :class="{ on: b.active && trying === null }"
      :style="{ '--flag': b.lit && !colored ? 'var(--accent)' : `var(--flag-${b.color})` }"
    >
      <button
        class="star"
        :class="{ saved: b.saved }"
        :title="b.saved ? 'Rename' : 'Save'"
        :aria-label="`${b.saved ? 'Rename' : 'Save'} ${b.name}`"
        @click="naming = b.plan_id"
      >
        <Glyph name="star" />
      </button>
      <NameField
        v-if="naming === b.plan_id"
        class="naming"
        aria-label="Board name"
        :name="b.name"
        @end="(typed, entered) => rename(b, typed, entered)"
      />
      <button
        v-else
        class="name"
        role="tab"
        :aria-selected="b.active && trying === null"
        :title="b.name"
        @click="open(b)"
        @dblclick="naming = b.plan_id"
      >
        {{ b.name }}
      </button>
      <button
        class="flag"
        :class="{ lit: b.lit }"
        :aria-pressed="b.lit"
        :title="`${b.lit ? 'In the shop' : 'Show in the shop'} · right-click for another colour`"
        :aria-label="`Show ${b.name} in the shop`"
        @click="light(b)"
        @contextmenu.prevent="paint(b)"
      >
        <i />
      </button>
      <button
        v-if="boards.length > 1 || b.loses || b.saved"
        class="close"
        :class="{ sure: closing === b.plan_id }"
        :title="closing === b.plan_id ? 'Not saved: click again to close' : 'Close'"
        :aria-label="`Close ${b.name}`"
        @click="close(b)"
      >
        ×
      </button>
    </div>
    <div v-if="trying !== null" class="tab on trying">
      <span class="name" role="tab" aria-selected="true" :title="trying">{{ trying }}</span>
    </div>
    <button class="more" :title="`New board (${CTRL}+T)`" aria-label="New board" @click="newPlan()">
      ＋
    </button>
    <button
      v-if="trying === null && (active?.loses || active?.saved)"
      class="more"
      title="Duplicate this board"
      aria-label="Duplicate this board"
      @click="edit({ kind: 'duplicate' })"
    >
      <Glyph name="duplicate" />
    </button>
  </div>
</template>

<style scoped>
  .tabs {
    flex: 1;
    display: flex;
    align-items: flex-end;
    min-width: 0;
    /* The tab that's up stands on the bar's line, and covers it. */
    margin-bottom: -1px;
  }

  .tab {
    flex: 0 1 auto;
    display: flex;
    align-items: center;
    position: relative;
    min-width: 84px;
    max-width: 200px;
    height: 38px;
    padding: 0 4px;
    border: 1px solid transparent;
    border-bottom: 0;
    color: var(--muted);
  }

  .tab.on {
    /* The names of the others give way first. */
    flex-shrink: 0.35;
    border-color: var(--gold-line);
    background: #121924;
    color: var(--text);
  }

  button {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 30px;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
  }

  .name {
    flex: 0 1 auto;
    display: block;
    min-width: 0;
    overflow: hidden;
    font-size: var(--fs-body);
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .trying {
    padding: 0 12px;
    font-style: italic;
  }

  .tab:hover {
    color: var(--text);
  }

  .naming {
    flex: 0 1 130px;
    min-width: 90px;
    height: 26px;
    padding: 0 6px;
    border: 1px solid var(--accent);
    border-radius: 2px;
    background: rgba(4, 7, 11, 0.55);
    color: var(--text);
    font-size: var(--fs-body);
    font-weight: 600;
    outline: none;
  }

  .naming::selection {
    background: color-mix(in srgb, var(--accent) 45%, transparent);
    color: #fff;
  }

  .star {
    width: 24px;
    color: var(--faint);
  }

  .star svg {
    width: 15px;
    height: 15px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
  }

  .star.saved {
    color: var(--accent);
  }

  .star.saved svg {
    fill: currentColor;
  }

  /* The others keep their room for their names: their × comes with the pointer, over the name's end. */
  .tab:not(.on) .star:not(.saved) {
    display: none;
  }

  .tab:not(.on) .close {
    position: absolute;
    right: 28px;
    visibility: hidden;
    background: #1b222c;
  }

  .tab:not(.on):hover .close,
  .tab:not(.on) .close.sure {
    visibility: visible;
  }

  .star:hover,
  .more:hover {
    color: var(--gold-bright);
  }

  .flag {
    width: 24px;
  }

  /* As the shop's: a pennant. */
  .flag i {
    width: 12px;
    height: 17px;
    background: color-mix(in srgb, var(--flag) 28%, #1b222c);
    clip-path: polygon(0 0, 100% 0, 100% 100%, 50% 76%, 0 100%);
  }

  .flag:hover i {
    background: color-mix(in srgb, var(--flag) 60%, #1b222c);
  }

  .flag.lit i {
    background: var(--flag);
  }

  .close {
    width: 20px;
    color: var(--faint);
    font-size: 17px;
    line-height: 1;
  }

  .close:hover {
    color: var(--text);
  }

  .tab .close.sure {
    background: #4a2529;
    color: #ffaaa5;
  }

  .more {
    width: 32px;
    height: 38px;
    color: var(--muted);
    font-size: 14px;
  }

  .more svg {
    width: 17px;
    height: 17px;
  }
</style>
