<script setup lang="ts">
  // One of Explorer's cards: a champion with their star and items, a trait at a breakpoint, or an
  // item. One the games are without is only its name: nothing else about it matters. So is an item on
  // anyone: the table is of who should hold it.
  import { computed } from 'vue';
  import { tips } from '../tips/tips';
  import type { CatalogIndex } from '../catalog';
  import type { Term } from '../../contract';
  import Face from '../parts/Face.vue';
  import TermIcon from '../parts/TermIcon.vue';
  import { isAnyStar, isOnAnyone, room, withItem, type Card, type CardItem } from './cards';
  import type { Filters } from './filters';

  const props = defineProps<{
    index: CatalogIndex;
    filters: Filters;
    card: Card;
    /** Its place among them. */
    at: number;
  }>();
  const emit = defineEmits<{
    /** An item is to be picked for it, beside what was clicked. */
    pick: [opener: HTMLElement];
  }>();
  const { cards, put, flip, drop, turn, hold, clearItem } = props.filters;

  const term = computed(() => props.card.term);
  const name = computed(() =>
    term.value.kind === 'trait'
      ? (props.index.trait(term.value.id)?.name ?? term.value.id)
      : props.index.nameOf(term.value.id)
  );
  const plain = computed(() => isOnAnyone(cards.value, props.at));
  const star = computed(() =>
    term.value.kind === 'unit' && !isAnyStar(term.value) ? term.value.star : 0
  );
  const pickStar = (star: number) =>
    put(props.at, { term: { kind: 'unit', id: term.value.id, star, exact: true } });

  /** What a trait's count is about: at that breakpoint, and no further. */
  function countTitle({ id, count }: Extract<Term, { kind: 'trait' }>) {
    const next = props.index.trait(id)?.breakpoints.find((n) => n > count);
    return `${next ? `At ${count}, not yet ${next}` : `At ${count}`} · Click for the next breakpoint`;
  }
  const canFlip = ({ id, without }: CardItem) => !!withItem(props.card.items, id, !without);
  const saying = (name: string, without: boolean) =>
    without ? `Without ${name} · Click for with` : `With ${name} · Click for not`;
</script>

<template>
  <div class="filter" :class="{ without: card.without }">
    <div class="term">
      <TermIcon v-if="plain" :index="index" :term="term" />
      <button
        v-else
        class="flip"
        :class="{ struck: card.without }"
        :aria-label="saying(name, card.without)"
        v-on="tips.label(saying(name, card.without))"
        @click="flip(at)"
      >
        <TermIcon :index="index" :term="term" />
      </button>
      <div class="what">
        <span class="name">{{ name }}</span>
        <small v-if="term.kind === 'item' && !plain">On anyone</small>
        <small v-else-if="term.kind === 'trait' && card.without">At {{ term.count }}</small>
        <button
          v-else-if="term.kind === 'trait'"
          class="count"
          v-on="tips.label(countTitle(term))"
          @click="turn(at)"
        >
          Exactly <b>{{ term.count }}</b>
        </button>
      </div>
      <span
        v-if="term.kind === 'unit' && !card.without"
        class="stars"
        v-on="tips.label(star ? `Only ${star}★` : 'Any star')"
      >
        <button
          v-for="n in 3"
          :key="n"
          :class="{ on: n <= star }"
          :aria-label="`${n} star`"
          :aria-pressed="n === star"
          @click="pickStar(n)"
        >
          ★
        </button>
      </span>
      <button
        v-if="term.kind !== 'unit' && !card.without && !plain"
        class="not"
        v-on="tips.label('Only games without it')"
        @click="flip(at)"
      >
        not
      </button>
      <button
        class="dismiss"
        v-on="tips.label('Remove')"
        :aria-label="`Remove ${name}`"
        @click="drop(at)"
      >
        ×
      </button>
    </div>
    <div v-if="term.kind === 'unit' && !card.without" class="items">
      <span v-for="(item, nth) in card.items" :key="nth" class="item">
        <button
          class="flip"
          :class="{ struck: item.without }"
          :disabled="!canFlip(item)"
          :aria-label="saying(index.nameOf(item.id), item.without)"
          v-on="tips.label(saying(index.nameOf(item.id), item.without))"
          @click="hold(at, item.id, !item.without)"
        >
          <Face :id="item.id" :index="index" />
        </button>
        <button
          class="clear"
          :aria-label="`Clear ${index.nameOf(item.id)}`"
          v-on="tips.label('Clear · With or without it')"
          @click="clearItem(at, nth)"
        >
          ×
        </button>
      </span>
      <button
        v-for="n in room(card.items)"
        :key="`+${n}`"
        class="add"
        v-on="tips.label('Add an item')"
        aria-label="Add an item"
        @click="emit('pick', $event.currentTarget as HTMLElement)"
      >
        +
      </button>
      <button class="not" v-on="tips.label('Only games without them')" @click="flip(at)">
        not
      </button>
    </div>
  </div>
</template>

<style scoped>
  .filter {
    padding: 6px 4px 6px 7px;
    border: 1px solid var(--gold-line);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--accent) 7%, var(--deep));
    cursor: grab;
    touch-action: none;
  }
  .without {
    border-color: color-mix(in srgb, var(--bad) 45%, transparent);
    background: color-mix(in srgb, var(--bad) 9%, var(--deep));
  }
  .term {
    display: flex;
    align-items: center;
    gap: 7px;
    min-height: 34px;
  }
  button {
    padding: 0;
    border: 0;
    background: none;
  }
  .flip {
    position: relative;
    display: block;
    flex: none;
  }
  /* The button is what's hovered: it says what a click does. */
  .flip > * {
    pointer-events: none;
  }
  .term > .face,
  .flip .face {
    width: 34px;
    height: 34px;
  }
  .flip .hex {
    --s: 26px;
    margin: 0 4px;
  }
  .flip:hover:enabled {
    filter: brightness(1.2);
  }
  .flip:disabled {
    opacity: 1;
  }
  .struck > * {
    filter: grayscale(0.7) brightness(0.6);
  }
  .struck .face {
    border-color: var(--bad);
  }
  .struck::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(to top right, transparent 46%, var(--bad) 46% 54%, transparent 54%);
    pointer-events: none;
  }
  .what {
    flex: 1;
    min-width: 0;
  }
  .name {
    display: block;
    overflow: hidden;
    font-size: var(--fs-small);
    font-weight: 600;
    line-height: 16px;
    overflow-wrap: anywhere;
  }
  .without .name {
    color: color-mix(in srgb, var(--bad) 55%, var(--text));
  }
  small,
  .count {
    color: var(--muted);
    font-size: var(--fs-caption);
    line-height: 16px;
  }
  .count b {
    color: var(--gold-bright);
  }
  .count:hover {
    color: #fff;
  }
  .stars {
    display: flex;
    flex: none;
  }
  .stars button {
    width: 19px;
    height: 30px;
    color: var(--unlit);
    font-size: 18px;
    line-height: 28px;
  }
  .stars .on {
    color: var(--gold-bright);
  }
  .stars button:hover {
    color: #fff;
  }
  .dismiss {
    flex: none;
    width: 22px;
    height: 28px;
    color: var(--muted);
  }
  .dismiss:hover {
    color: #fff;
  }
  .not {
    flex: none;
    height: 20px;
    padding: 0 7px;
    border: 1px dashed var(--unlit);
    border-radius: 10px;
    color: var(--muted);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.06em;
    line-height: 1;
    text-transform: uppercase;
  }
  .not:hover {
    border-color: var(--bad);
    color: var(--bad);
  }
  .items {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-top: 7px;
  }
  .items .not {
    margin: 0 4px 0 auto;
  }
  .item {
    position: relative;
  }
  .item .face,
  .add {
    width: 30px;
    height: 30px;
  }
  .add {
    border: 1px dashed var(--unlit);
    border-radius: var(--radius);
    color: #7b7669;
    font-size: 17px;
    line-height: 1;
  }
  .add:hover {
    border-color: var(--gold-bright);
    color: var(--gold-bright);
  }
  .clear {
    position: absolute;
    top: -7px;
    right: -6px;
    z-index: 1;
    width: 17px;
    height: 17px;
    border: 1px solid #6b7280;
    border-radius: 50%;
    background: #2a313c;
    color: #fff;
    font-size: 12px;
    line-height: 1;
    opacity: 0;
  }
  .item:hover .clear,
  .clear:focus-visible {
    opacity: 1;
  }
  .clear:hover {
    background: var(--gold-bright);
    color: var(--deep);
  }
</style>
