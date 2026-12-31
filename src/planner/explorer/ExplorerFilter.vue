<script setup lang="ts">
  // One of Explorer's filters: the terms it takes any of, or for "Without", none of. Each has its own
  // control: a champion's stars, who holds an item, a trait's breakpoint.
  import type { CatalogIndex } from '../catalog';
  import { MAX_ANY, type Explorer } from './explorer';
  import Face from '../parts/Face.vue';
  import type { Filter, Term } from '../contract/statsTypes';
  import TermIcon from '../parts/TermIcon.vue';
  import { termKey } from '../terms';

  const props = defineProps<{
    index: CatalogIndex;
    explorer: Explorer;
    filter: Filter;
    /** Its place among them. */
    at: number;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{
    /** Another term is wanted for it: the search box can have the keyboard. */
    or: [];
  }>();
  const { into, put, flip, drop, turn } = props.explorer;

  type UnitTerm = Extract<Term, { kind: 'unit' }>;
  /** The star clicked, or any again on the one that's there. */
  function star(nth: number, term: UnitTerm, n: number) {
    const to = term.star === n && !term.exact ? 1 : n;
    put(props.at, nth, { ...term, star: to, exact: term.exact && to < 3 });
  }
  const exact = (nth: number, term: UnitTerm) =>
    put(props.at, nth, { ...term, exact: !term.exact });
  function starsTitle({ star, exact }: UnitTerm) {
    if (star === 1 && !exact) return 'Any star';
    return exact && star < 3 ? `Only ${star}★` : `${star}★ or better`;
  }
  /** What boards a trait's count is about: at that breakpoint, and no further. */
  function countTitle({ id, count }: Extract<Term, { kind: 'trait' }>) {
    const next = props.index.trait(id)?.breakpoints.find((n) => n > count);
    return `${next ? `At ${count}, not yet ${next}` : `At ${count}`} · Click for the next breakpoint`;
  }
  const nameOf = (term: Term) =>
    term.kind === 'trait'
      ? (props.index.trait(term.id)?.name ?? term.id)
      : props.index.nameOf(term.id);

  function askOr() {
    into.value = into.value === props.at ? null : props.at;
    emit('or');
  }
</script>

<template>
  <div class="filter" :class="{ without: filter.without, into: into === at }">
    <template v-for="(term, nth) in filter.any" :key="termKey(term)">
      <span v-if="nth" class="between">or</span>
      <div class="term">
        <TermIcon :index="index" :term="term" :style-at="styleAt" />
        <span class="name" :title="nameOf(term)">{{ nameOf(term) }}</span>
        <span v-if="term.kind === 'unit'" class="stars" :title="starsTitle(term)">
          <button
            v-for="n in 3"
            :key="n"
            :class="{ on: term.exact ? n === term.star || n < term.star : n <= term.star }"
            :aria-label="`${n} star`"
            @click="star(nth, term, n)"
          >
            ★</button
          ><button
            v-if="term.star < 3"
            class="better"
            :class="{ on: !term.exact }"
            aria-label="or better"
            :aria-pressed="!term.exact"
            @click="exact(nth, term)"
          >
            +
          </button>
        </span>
        <button
          v-else-if="term.kind === 'item'"
          class="turn"
          :title="term.on ? `On ${index.nameOf(term.on)}` : 'On anyone'"
          @click="turn(at, nth)"
        >
          on <Face v-if="term.on" :id="term.on" :index="index" /><template v-else>anyone</template>
        </button>
        <button
          v-else-if="term.kind === 'trait'"
          class="turn count"
          :title="countTitle(term)"
          @click="turn(at, nth)"
        >
          exactly <b>{{ term.count }}</b>
        </button>
        <button
          class="dismiss"
          title="Remove"
          :aria-label="`Remove ${nameOf(term)}`"
          @click="drop(at, nth)"
        >
          ×
        </button>
      </div>
    </template>
    <div class="foot">
      <button :aria-pressed="!filter.without" @click="filter.without && flip(at)">With</button>
      <button :aria-pressed="filter.without" @click="filter.without || flip(at)">Without</button>
      <button
        v-if="filter.any.length < MAX_ANY"
        class="or"
        :aria-pressed="into === at"
        @click="askOr"
      >
        or…
      </button>
    </div>
  </div>
</template>

<style scoped>
  .filter {
    --edge: var(--gold-line);
    padding: 3px 3px 1px 6px;
    border: 1px solid var(--edge);
    border-left: 3px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .without {
    --edge: rgba(248, 113, 113, 0.3);
    border-left-color: var(--loss);
    background: color-mix(in srgb, var(--loss) 8%, transparent);
  }
  .into {
    --edge: var(--accent);
  }
  .term {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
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
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: var(--fs-small);
    font-weight: 600;
    line-height: 16px;
    overflow-wrap: anywhere;
  }
  .between {
    display: block;
    margin: -2px 0 -3px 8px;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  button {
    padding: 0;
    border: 0;
    background: none;
  }
  .stars {
    display: flex;
    flex: none;
  }
  .stars button {
    width: 19px;
    height: 30px;
    color: #5b5648;
    font-size: 18px;
    line-height: 28px;
  }
  .stars .on {
    color: var(--gold-bright);
  }
  .stars button:hover,
  .turn:hover,
  .foot button:hover {
    color: #fff;
  }
  .turn {
    height: 26px;
    display: flex;
    flex: none;
    align-items: center;
    gap: 5px;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .turn .face {
    width: 20px;
    height: 20px;
  }
  .count b {
    min-width: 14px;
    color: var(--gold-bright);
    font-size: var(--fs-small);
  }
  button.dismiss {
    width: 24px;
    height: 28px;
    color: var(--muted);
  }
  .foot {
    display: flex;
    gap: 4px;
    height: 24px;
    font-size: var(--fs-caption);
  }
  .foot button {
    padding: 0 5px;
    color: var(--muted);
  }
  .foot button:first-child {
    padding-left: 0;
  }
  .foot button[aria-pressed='true'] {
    color: var(--accent);
    font-weight: 600;
  }
  .without .foot button[aria-pressed='true']:not(.or) {
    color: var(--loss);
  }
  .or {
    min-width: 40px;
    margin-left: auto;
  }
  .foot .or[aria-pressed='true'] {
    color: var(--gold-bright);
  }
</style>
