<script setup lang="ts">
  // One of Explorer's filters: games with something, or without it. Each has its own control: a
  // champion's star, who holds an item, a trait's breakpoint.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import { anyStar, isAnyStar, type Card, type Explorer } from './explorer';
  import Face from '../parts/Face.vue';
  import type { Term } from '../contract/statsTypes';
  import TermIcon from '../parts/TermIcon.vue';

  const props = defineProps<{
    index: CatalogIndex;
    explorer: Explorer;
    card: Card;
    /** Its place among them. */
    at: number;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const { put, flip, drop, turn } = props.explorer;

  const term = computed(() => props.card.term);
  const name = computed(() =>
    term.value.kind === 'trait'
      ? (props.index.trait(term.value.id)?.name ?? term.value.id)
      : props.index.nameOf(term.value.id)
  );
  const star = computed(() =>
    term.value.kind === 'unit' && !isAnyStar(term.value) ? term.value.star : 0
  );
  /** Left out, a champion can be at any star: the one that's lit goes out again. */
  function pick(n: number) {
    const { id } = term.value;
    const none = props.card.without && star.value === n;
    put(props.at, { term: none ? anyStar(id) : { kind: 'unit', id, star: n, exact: true } });
  }
  /** What boards a trait's count is about: at that breakpoint, and no further. */
  function countTitle({ id, count }: Extract<Term, { kind: 'trait' }>) {
    const next = props.index.trait(id)?.breakpoints.find((n) => n > count);
    return `${next ? `At ${count}, not yet ${next}` : `At ${count}`} · Click for the next breakpoint`;
  }
</script>

<template>
  <div class="filter" :class="{ without: card.without }">
    <div class="term">
      <TermIcon :index="index" :term="term" :style-at="styleAt" />
      <span class="name" :title="name">{{ name }}</span>
      <span v-if="term.kind === 'unit'" class="stars" :title="star ? `Only ${star}★` : 'Any star'">
        <button
          v-for="n in 3"
          :key="n"
          :class="{ on: n <= star }"
          :aria-label="`${n} star`"
          :aria-pressed="n === star"
          @click="pick(n)"
        >
          ★
        </button>
      </span>
      <button
        v-else-if="term.kind === 'item'"
        class="turn"
        :title="term.on ? `On ${index.nameOf(term.on)}` : 'On anyone'"
        @click="turn(at)"
      >
        on <Face v-if="term.on" :id="term.on" :index="index" /><template v-else>anyone</template>
      </button>
      <button
        v-else-if="term.kind === 'trait'"
        class="turn count"
        :title="countTitle(term)"
        @click="turn(at)"
      >
        exactly <b>{{ term.count }}</b>
      </button>
      <button class="dismiss" title="Remove" :aria-label="`Remove ${name}`" @click="drop(at)">
        ×
      </button>
    </div>
    <div class="foot">
      <button :aria-pressed="!card.without" @click="card.without && flip(at)">With</button>
      <button :aria-pressed="card.without" @click="card.without || flip(at)">Without</button>
    </div>
  </div>
</template>

<style scoped>
  .filter {
    --edge: var(--gold-line);
    padding: 3px 3px 1px 6px;
    border: 1px solid var(--edge);
    border-left: 3px solid var(--accent);
    cursor: grab;
    touch-action: none;
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .without {
    --edge: rgba(248, 113, 113, 0.3);
    border-left-color: var(--loss);
    background: color-mix(in srgb, var(--loss) 8%, transparent);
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
  .without .foot button[aria-pressed='true'] {
    color: var(--loss);
  }
</style>
