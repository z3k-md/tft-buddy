<script setup lang="ts">
  // The board's own bar: the plan's name and what acts on the whole plan. On a snapshot it also says
  // which plan the highlights are on, and moves them here.
  import { computed, ref } from 'vue';
  import type { BoardSeen } from './types';
  import Glyph from './Glyph.vue';
  import NameField from './NameField.vue';
  import { renamed } from './plans';
  import type { PlanView } from './planView';
  import type { PlanActions } from './usePlanActions';
  import { CTRL } from '../platform';

  const props = defineProps<{
    plan: PlanView;
    /** The board Snapshot would copy; null hides the button. */
    board: BoardSeen | null;
    actions: PlanActions;
  }>();
  const emit = defineEmits<{
    snapshot: [];
    /** The search box can have the keyboard back. */
    focusSearch: [];
  }>();
  const { edit, undo, copyCode, reading } = props.actions;
  const canClear = computed(() => !!props.plan.units.length || !!props.plan.bonus_traits.length);

  const editing = ref(false);
  function rename(typed: string | null, entered: boolean) {
    editing.value = false;
    const { plan } = props;
    const name = typed !== null && renamed(plan, typed, entered);
    if (name) void edit({ kind: 'rename', plan_id: plan.id, name });
    emit('focusSearch');
  }
</script>

<template>
  <div class="board-head">
    <NameField
      v-if="editing"
      class="board-title-input"
      aria-label="Plan name"
      :name="plan.name"
      @end="rename"
    />
    <div v-else class="board-name">
      <span
        class="board-title"
        :title="`${plan.name} (double-click to ${plan.saved ? 'rename' : 'save'})`"
        @dblclick="editing = true"
        >{{ plan.name }}</span
      >
      <div class="title-tools">
        <button
          :title="plan.saved ? 'Rename this plan' : 'Name this plan to save it'"
          :aria-label="plan.saved ? 'Rename this plan' : 'Name this plan to save it'"
          @click="editing = true"
        >
          <Glyph name="rename" />
        </button>
        <button
          :class="{ off: !plan.hasCode }"
          title="Copy the team code (paste it in the game's planner)"
          aria-label="Copy the team code"
          @click="copyCode"
        >
          <Glyph name="copy" />
        </button>
      </div>
      <span v-if="plan.followed" class="highlights" :title="plan.followed"
        >Highlights on <b>{{ plan.followed }}</b></span
      >
    </div>
    <div class="board-tools">
      <button v-if="plan.followed" class="tool" @click="edit({ kind: 'follow' })">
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
      <button class="tool" :disabled="!plan.canUndo" :title="`Undo (${CTRL}+Z)`" @click="undo">
        <Glyph name="undo" /><span>Undo</span>
      </button>
      <button
        class="tool"
        :disabled="!canClear"
        title="Remove every unit and +1 trait (undoable)"
        @click="edit({ kind: 'clear' })"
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
