<script setup lang="ts">
  // This game's boards, then the saved ones, each group under its heading. A click opens a board.
  // Save (naming it), rename and the two-click delete stay in the library.
  import { computed, nextTick, onBeforeUnmount, onDeactivated, ref } from 'vue';
  import Art from './Art.vue';
  import { costVar, type CatalogIndex } from './catalog';
  import { planFaces } from './stats';
  import { MAX_NAME_CHARS, type PlanSummary } from './types';
  import { useIcons } from '../art';

  const props = defineProps<{
    index: CatalogIndex;
    /** The unsaved ones first. */
    plans: PlanSummary[];
    activeId: string;
    cursor: number;
    /** Said when the list is empty. */
    none: string;
  }>();
  const emit = defineEmits<{
    load: [id: string];
    rename: [id: string, name: string];
    remove: [id: string];
    hover: [i: number];
    done: [];
  }>();

  const icons = useIcons();
  const editing = ref<string | null>(null);
  const draft = ref('');
  const confirming = ref<string | null>(null);
  let confirmTimer = 0;
  const input = ref<HTMLInputElement[] | null>(null);
  onBeforeUnmount(() => clearTimeout(confirmTimer));
  onDeactivated(() => {
    clearTimeout(confirmTimer);
    confirming.value = null;
    editing.value = null;
  });

  const cards = computed(() =>
    props.plans.map((plan, i) => ({
      plan,
      ...planFaces(props.index, plan),
      /** Over the first of each group. */
      heading:
        plan.saved === props.plans[i - 1]?.saved ? '' : plan.saved ? 'Saved boards' : 'This game',
    }))
  );

  async function startRename(p: PlanSummary) {
    editing.value = p.id;
    draft.value = p.name;
    await nextTick();
    input.value?.[0]?.select();
  }

  /** Ends a rename: saves a non-empty name, or keeps the old one. Enter (`entered`) alone saves an
   * unsaved board under the name it has. */
  function finish(p: PlanSummary, save: boolean, entered = false) {
    if (editing.value !== p.id) return;
    editing.value = null;
    const name = draft.value.trim();
    if (save && name && (name !== p.name || (entered && !p.saved))) emit('rename', p.id, name);
    emit('done');
  }

  function askRemove(id: string) {
    if (confirming.value === id) {
      confirming.value = null;
      emit('remove', id);
      return;
    }
    confirming.value = id;
    clearTimeout(confirmTimer);
    confirmTimer = window.setTimeout(() => (confirming.value = null), 2500);
  }
</script>

<template>
  <div class="plans">
    <template v-for="({ plan: p, faces, more, heading }, i) in cards" :key="p.id">
      <div v-if="heading" class="label">{{ heading }}</div>
      <div
        class="plan"
        :class="{ active: p.id === activeId }"
        :aria-current="i === cursor"
        @pointermove="emit('hover', i)"
      >
        <button
          class="open"
          :title="p.name"
          :aria-label="'Open ' + p.name"
          @click="emit('load', p.id)"
        />
        <div class="top">
          <input
            v-if="editing === p.id"
            ref="input"
            v-model="draft"
            class="rename"
            aria-label="Comp name"
            :maxlength="MAX_NAME_CHARS"
            @keydown.enter.stop.prevent="finish(p, true, true)"
            @keydown.esc.stop.prevent="finish(p, false)"
            @blur="finish(p, true)"
          />
          <span v-else class="name">{{ p.name }}</span>
          <span v-if="p.id === activeId" class="active-label">Active</span>
          <button
            v-if="!p.saved && editing !== p.id"
            class="save"
            title="Name it to keep it after this game"
            :aria-label="'Save ' + p.name"
            @click="startRename(p)"
          >
            Save
          </button>
          <button
            v-else-if="p.saved"
            class="edit"
            title="Rename comp"
            :aria-label="'Rename ' + p.name"
            @click="startRename(p)"
          >
            <svg
              width="14"
              height="14"
              viewBox="0 0 20 20"
              fill="none"
              stroke="currentColor"
              stroke-width="1.6"
              aria-hidden="true"
            >
              <path
                d="M12.6 4.4 15.6 7.4M4 16l.8-3.6 8.6-8.6a1.4 1.4 0 0 1 2 0l1 1a1.4 1.4 0 0 1 0 2l-8.6 8.6z"
              />
            </svg>
          </button>
          <button
            class="delete"
            :class="{ confirm: confirming === p.id }"
            :title="confirming === p.id ? 'Click again to delete' : 'Delete comp'"
            :aria-label="(confirming === p.id ? 'Confirm delete ' : 'Delete ') + p.name"
            @click="askRemove(p.id)"
          >
            {{ confirming === p.id ? 'Delete?' : '×' }}
          </button>
        </div>
        <div class="faces">
          <span
            v-for="u in faces"
            :key="u.id"
            class="face"
            :style="{ '--c': costVar(u.cost) }"
            :title="u.name"
          >
            <Art :src="icons.unit(u.id, u.icon)" :label="u.name" />
          </span>
          <span v-if="more > 0" class="more">+{{ more }}</span>
        </div>
      </div>
    </template>
    <p v-if="!plans.length" class="empty">{{ none }}</p>
  </div>
</template>

<style scoped>
  .plans {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    gap: 6px;
    overflow-y: auto;
    scrollbar-width: thin;
    padding-right: 4px;
  }
  .plan {
    position: relative;
    padding: 7px 10px 9px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--raised);
  }
  .plan.active {
    background: linear-gradient(110deg, #143334, #16262e);
    border-color: #398e84;
    box-shadow: inset 3px 0 #5addc5;
  }
  .label {
    grid-column: 1 / -1;
    padding: 1px 11px 3px;
    font-size: var(--fs-caption);
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .plan + .label {
    padding-top: 10px;
  }
  .open {
    position: absolute;
    inset: 0;
    width: 100%;
    border: none;
    background: none;
    padding: 0;
  }
  .plan[aria-current='true'] .open,
  .open:hover {
    box-shadow: inset 0 0 0 1px var(--accent);
    background: rgba(255, 255, 255, 0.035);
  }
  .top,
  .faces {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .top {
    margin-bottom: 5px;
  }
  .name,
  .rename {
    min-width: 0;
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .rename {
    position: relative;
    height: 22px;
    border: 1px solid var(--accent);
    background: #0b0f14;
    outline: none;
  }
  .active-label,
  .empty,
  .more {
    font:
      600 var(--fs-caption) 'Segoe UI',
      sans-serif;
    color: var(--muted);
  }
  .active-label {
    color: #72e4d4;
    margin-right: 4px;
  }
  .edit,
  .save,
  .delete {
    position: relative;
    display: grid;
    place-items: center;
    height: 22px;
    min-width: 22px;
    padding: 0 4px;
    background: none;
    border: 0;
    color: var(--muted);
  }
  .save {
    color: var(--accent);
    font-size: var(--fs-caption);
    font-weight: 600;
  }
  .edit:hover,
  .save:hover {
    color: var(--gold-bright);
    background: var(--accent-dim);
  }
  .delete:hover,
  .delete.confirm {
    color: #ffaaa5;
    background: #f8717126;
  }
  .delete.confirm {
    font-size: var(--fs-caption);
    font-weight: 700;
  }
  .faces {
    height: 26px;
    gap: 3px;
  }
  .face {
    width: 26px;
    height: 26px;
    overflow: hidden;
    border: 1.5px solid var(--c);
    border-radius: var(--radius);
  }
</style>
