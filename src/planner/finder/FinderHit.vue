<script setup lang="ts">
  // One thing the text can mean. A click does as Enter does on it: a champion or an emblem goes on
  // the board, a comp opens as one, anything else is searched for. "filter", like Tab, always
  // searches for it.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import TermIcon from '../parts/TermIcon.vue';
  import type { TermHit } from '../search/termSearch';
  import { MAX_COPIES, type Hex } from '../../contract';
  import { useUnitDrag } from '../drag/useUnitDrag';
  import { tips } from '../tips/tips';

  const props = defineProps<{
    index: CatalogIndex;
    hit: TermHit;
    typed: string;
    lit: boolean;
    /** It goes on the board. */
    adds: boolean;
    /** Copies there already. */
    copies: number;
  }>();
  const emit = defineEmits<{
    enter: [];
    filter: [];
    drop: [unitId: string, hex: Hex];
  }>();

  /** The name, split around what was typed of it. */
  const name = computed(() => {
    const { name } = props.hit;
    const lower = name.toLowerCase();
    const whole = props.typed.trim().toLowerCase();
    const typed = lower.includes(whole) ? whole : (whole.split(/\s+/).at(-1) ?? '');
    const at = lower.indexOf(typed);
    if (at < 0) return { before: name, match: '', after: '' };
    const end = at + typed.length;
    return { before: name.slice(0, at), match: name.slice(at, end), after: name.slice(end) };
  });

  const term = computed(() => (props.hit.kind === 'Comp' ? props.hit.carry : props.hit.term));
  const drag = useUnitDrag(
    () => term.value.id,
    () => props.adds && props.hit.kind === 'Champion' && props.copies < MAX_COPIES,
    (hex) => emit('drop', term.value.id, hex)
  );
  const does = computed(() => (props.hit.kind === 'Comp' ? 'open' : props.adds ? 'add' : 'filter'));
  function click(e: MouseEvent) {
    if (!drag.clicked()) return;
    if (e.ctrlKey || e.metaKey) emit('filter');
    else emit('enter');
  }
</script>

<template>
  <div class="hit" :aria-current="lit" v-on="drag.presses" @click="click">
    <TermIcon :index="index" :term="term" />
    <span class="name"
      >{{ name.before }}<b>{{ name.match }}</b
      >{{ name.after }}</span
    >
    <span v-if="copies" class="on" v-on="tips.label('On your board')">✓</span>
    <span class="kind">{{ hit.kind }}</span>
    <span v-if="lit" class="does"><kbd>↵</kbd>{{ does }}</span>
    <button
      v-if="adds"
      class="does"
      v-on="tips.label('Search for it')"
      @pointerdown.stop
      @click.stop="emit('filter')"
    >
      <kbd v-if="lit">Tab</kbd>filter
    </button>
  </div>
</template>

<style scoped>
  .hit {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 34px;
    padding: 0 6px;
    border-radius: var(--radius);
    cursor: pointer;
  }
  .hit:hover {
    background: var(--hover);
  }
  .hit[aria-current='true'] {
    background: color-mix(in srgb, var(--accent) 17%, transparent);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .face {
    width: 26px;
    height: 26px;
    border-width: 1px;
  }
  .hex {
    --s: 22px;
    margin: 0 2px;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: pre;
  }
  .name b {
    color: var(--gold-bright);
  }
  .on {
    color: var(--picked);
    font-weight: 800;
  }
  .kind,
  .does {
    color: var(--muted);
    font-size: var(--fs-caption);
    white-space: nowrap;
  }
  .kind {
    flex: 1;
  }
  button.does {
    padding: 2px 0;
    background: none;
    border: 0;
  }
  .hit:not([aria-current='true'], :hover) button {
    visibility: hidden;
  }
  button.does:hover {
    color: var(--gold-bright);
  }
  kbd {
    margin-right: 5px;
    padding: 0 4px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.07);
    color: var(--text);
    font-family: inherit;
    font-size: var(--fs-caption);
    font-weight: 600;
  }
</style>
