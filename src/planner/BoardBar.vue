<script setup lang="ts">
  // The board's own bar: the plan's name, a pencil to rename it and a button that copies its team
  // code, then Snapshot (where the build reads the board), Undo and Clear. On a snapshot, it also says
  // which plan the highlights are on and moves them here. The pencil (or a double-click) turns the
  // name into a field: Enter or a click away saves it, Esc keeps the old name. The planner makes the edits; `done` hands the
  // keyboard back to its search box.
  import { nextTick, ref } from 'vue';
  import { MAX_NAME_CHARS, type BoardSeen } from './types';
  import Glyph from './Glyph.vue';
  import { renamed } from './plans';
  import { CTRL } from '../platform';

  const props = defineProps<{
    /** The plan's name. */
    name: string;
    /** The player named it, so it's kept after the match. */
    saved: boolean;
    /** The plan the highlights are on, when it isn't this one. */
    highlights: string | null;
    /** The board Snapshot would copy; null hides the button. */
    board: BoardSeen | null;
    /** A snapshot is waiting for the board to stand still. */
    reading: boolean;
    canUndo: boolean;
    /** The plan has a unit or a +1 trait to clear. */
    canClear: boolean;
    /** The plan has a team code to copy. */
    codeOk: boolean;
  }>();
  const emit = defineEmits<{
    /** The name to save it under, trimmed: never empty, the old one only if it wasn't saved. */
    rename: [name: string];
    /** Editing the name ended, saved or not. */
    done: [];
    follow: [];
    snapshot: [];
    undo: [];
    clear: [];
    copy: [];
  }>();

  const editing = ref(false);
  const draft = ref('');
  const input = ref<HTMLInputElement | null>(null);
  async function start() {
    draft.value = props.name;
    editing.value = true;
    await nextTick();
    input.value?.select();
  }
  /** Enter (`entered`), Esc or a blur; the blur that follows Enter or Esc finds editing over and does
   * nothing. Enter alone saves an unsaved plan under the name it has. */
  function finish(save: boolean, entered = false) {
    if (!editing.value) return;
    editing.value = false;
    const name = save && renamed(props, draft.value, entered);
    if (name) emit('rename', name);
    emit('done');
  }
</script>

<template>
  <div class="board-head">
    <input
      v-if="editing"
      ref="input"
      v-model="draft"
      class="board-title-input"
      :maxlength="MAX_NAME_CHARS"
      spellcheck="false"
      aria-label="Plan name"
      @keydown.enter.prevent="finish(true, true)"
      @keydown.esc.prevent.stop="finish(false)"
      @blur="finish(true)"
    />
    <div v-else class="board-name">
      <span
        class="board-title"
        :title="`${name} (double-click to ${saved ? 'rename' : 'save'})`"
        @dblclick="start"
        >{{ name }}</span
      >
      <div class="title-tools">
        <button
          :title="saved ? 'Rename this plan' : 'Name this plan to save it'"
          :aria-label="saved ? 'Rename this plan' : 'Name this plan to save it'"
          @click="start"
        >
          <Glyph name="rename" />
        </button>
        <button
          :class="{ off: !codeOk }"
          title="Copy the team code (paste it in the game's planner)"
          aria-label="Copy the team code"
          @click="emit('copy')"
        >
          <Glyph name="copy" />
        </button>
      </div>
      <span v-if="highlights" class="highlights" :title="highlights"
        >Highlights on <b>{{ highlights }}</b></span
      >
    </div>
    <div class="board-tools">
      <button v-if="highlights" class="tool" @click="emit('follow')">
        <span>Make it the plan</span>
      </button>
      <button
        v-if="board"
        class="tool"
        :disabled="!board.units || reading"
        :title="
          board.units ? `Show your board in the game (${CTRL}+S)` : 'No board seen yet this match'
        "
        @click="emit('snapshot')"
      >
        <Glyph name="snapshot" /><span>{{ reading ? 'Reading board…' : 'Snapshot' }}</span>
      </button>
      <button class="tool" :disabled="!canUndo" :title="`Undo (${CTRL}+Z)`" @click="emit('undo')">
        <Glyph name="undo" /><span>Undo</span>
      </button>
      <button
        class="tool"
        :disabled="!canClear"
        title="Remove every unit and +1 trait (undoable)"
        @click="emit('clear')"
      >
        <Glyph name="clear" /><span>Clear</span>
      </button>
    </div>
  </div>
</template>

<style scoped>
  .board-head {
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--line);
  }

  .board-name {
    display: grid;
    grid-template-columns: auto 1fr;
    column-gap: 10px;
    align-content: center;
    align-items: center;
    height: var(--ctl-lg);
    min-width: 0;
  }

  /* The plan's name as the player wrote it, as Comps shows it too. */
  .board-title {
    min-width: 0;
    overflow: hidden;
    font-size: var(--fs-title);
    font-weight: 700;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--text);
  }

  /* What acts on the plan itself, quiet beside its name. */
  .title-tools {
    flex: none;
    display: flex;
    margin-left: -4px;
  }

  .title-tools button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 32px;
    padding: 0;
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
  }

  .title-tools button:hover {
    border-color: var(--gold-line);
    color: var(--gold-bright);
  }

  .title-tools svg {
    width: 18px;
    height: 18px;
  }

  /* No team code to copy. */
  .title-tools .off {
    color: var(--faint);
  }

  /* The name being edited: its real case, in a field the size of the title. */
  .board-title-input {
    flex: 0 1 320px;
    min-width: 0;
    height: var(--ctl);
    padding: 0 8px;
    border: 1px solid var(--accent);
    border-radius: 2px;
    background: rgba(4, 7, 11, 0.55);
    color: var(--text);
    font-size: var(--fs-title);
    font-weight: 700;
    outline: none;
  }

  .board-title-input::selection {
    background: color-mix(in srgb, var(--accent) 45%, transparent);
    color: #fff;
  }

  /* Under the name, within the bar's height. */
  .highlights {
    grid-column: 1 / -1;
    margin: -5px 0 -3px;
    overflow: hidden;
    color: var(--muted);
    font-size: var(--fs-caption);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .highlights b {
    color: var(--text);
  }

  .board-tools {
    flex: none;
    display: flex;
    gap: 8px;
    margin-left: auto;
  }

  .board-tools .tool {
    width: auto;
    height: var(--ctl-lg);
    gap: 8px;
    padding: 0 13px 0 11px;
  }
</style>
