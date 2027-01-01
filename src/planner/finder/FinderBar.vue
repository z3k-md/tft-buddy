<script setup lang="ts">
  // What the planner's search box holds: the terms as chips, each with what it changes, then what
  // is typed with the lit match written out after it.
  import { computed, ref } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import Delta from '../parts/Delta.vue';
  import Face from '../parts/Face.vue';
  import type { Finder } from './finder';
  import { plural } from '../../ui/numbers';
  import SearchBox from '../parts/SearchBox.vue';
  import type { Term } from '../../contract';
  import TermIcon from '../parts/TermIcon.vue';
  import { termKey, termName, unitsOf } from '../terms';
  import { tips } from '../tips/tips';

  const props = defineProps<{
    index: CatalogIndex;
    finder: Finder;
    /** The name suggested for a copy while its name is asked for. */
    naming: string | null;
  }>();
  const emit = defineEmits<{
    /** A team code was pasted. */
    code: [code: string];
    named: [name: string | null];
  }>();
  const { terms, text, hit, answer, drop, turn, turnExact } = props.finder;
  const units = computed(() => unitsOf(terms.value));

  /** The average without the term, in the answer on screen; components go together. */
  function without(term: Term, at: number): number | null | undefined {
    const first = terms.value.findIndex((t) =>
      term.kind === 'component' ? t.kind === 'component' : termKey(t) === termKey(term)
    );
    if (first !== at || !answer.value) return undefined;
    const key = termKey(term);
    const there = answer.value.terms.findIndex((t) => termKey(t) === key);
    return there < 0 ? undefined : answer.value.explored.without[there];
  }
  const chips = computed(() =>
    terms.value.map((term, at) => ({
      term,
      name: term.kind === 'trait' ? props.index.trait(term.id)?.name : props.index.nameOf(term.id),
      without: without(term, at),
    }))
  );

  /** What the lit match adds to the text. */
  const ghost = computed(() => {
    if (!hit.value) return '';
    const { term, name } = hit.value;
    const names = [name];
    // "penta" goes on as "kill 3": the count can follow the name.
    if (term.kind === 'trait') names.unshift(`${props.index.trait(term.id)?.name} ${term.count}`);
    const lastWord = text.value.trim().split(/\s+/).at(-1) ?? '';
    for (const typed of [text.value, lastWord])
      for (const whole of names)
        if (typed && whole.toLowerCase().startsWith(typed.toLowerCase()))
          return whole.slice(typed.length);
    return '';
  });

  const box = ref<InstanceType<typeof SearchBox> | null>(null);
  defineExpose({ input: computed(() => box.value?.input ?? null) });
</script>

<template>
  <SearchBox
    ref="box"
    v-model="text"
    :placeholder="terms.length ? 'and…' : 'Search champions, items, traits, comps'"
    :naming="naming"
    :ghost="ghost"
    @code="(code) => emit('code', code)"
    @named="(name) => emit('named', name)"
  >
    <span v-if="chips.length" class="chips">
      <span v-for="(c, i) in chips" :key="i" class="chip">
        <TermIcon :index="index" :term="c.term" />
        <button
          v-if="c.term.kind === 'trait'"
          class="step"
          v-on="tips.label('Next breakpoint')"
          @click="turn(i)"
        >
          {{ c.term.count }}<span class="name">&nbsp;{{ c.name }}</span>
        </button>
        <span v-else class="name" v-on="tips.whole(termName(index, c.term))">{{ c.name }}</span>
        <button
          v-if="c.term.kind === 'unit'"
          class="stars"
          v-on="tips.label('Next star')"
          @click="turn(i)"
        >
          {{ '★'.repeat(c.term.star) }}<i>{{ '★'.repeat(3 - c.term.star) }}</i>
        </button>
        <button
          v-if="c.term.kind === 'unit' && c.term.star < 3"
          class="better"
          :aria-pressed="!c.term.exact"
          :aria-label="`${c.term.star} ${plural(c.term.star, 'star')} or better`"
          v-on="tips.label(c.term.exact ? `Only ${c.term.star}★` : `${c.term.star}★ or better`)"
          @click="turnExact(i)"
        >
          +
        </button>
        <button
          v-if="c.term.kind === 'item' && units.length"
          class="on"
          v-on="tips.label(c.term.on ? `On ${index.nameOf(c.term.on)}` : 'On anyone')"
          @click="turn(i)"
        >
          <Face v-if="c.term.on" :id="c.term.on" :index="index" />
          <span v-else class="anyone">any</span>
        </button>
        <Delta
          v-if="chips.length > 1 && c.without !== undefined"
          v-on="tips.label('Against the games without it')"
          :of="answer?.explored.average ?? null"
          :than="c.without"
        />
        <button
          class="dismiss"
          v-on="tips.label('Remove')"
          :aria-label="`Remove ${termName(index, c.term)}`"
          @click="drop(i)"
        >
          ×
        </button>
      </span>
    </span>
  </SearchBox>
</template>

<style scoped>
  button {
    padding: 0;
    background: none;
    border: 0;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chips {
    display: flex;
    gap: 6px;
    min-width: 0;
  }
  .chip {
    display: flex;
    flex-shrink: 99;
    align-items: center;
    gap: 6px;
    min-width: 74px;
    height: 28px;
    padding: 0 6px 0 2px;
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    border: 1px solid var(--gold-line);
    border-radius: var(--radius);
    font-size: var(--fs-small);
    font-weight: 600;
    white-space: nowrap;
  }
  .chip:has(.stars) {
    flex-shrink: 1;
  }
  .chip:has(.on) {
    min-width: 76px;
  }
  .chip .face {
    width: 23px;
    height: 23px;
    border-width: 1px;
  }
  .chip .hex {
    --s: 20px;
  }
  .step {
    display: flex;
    min-width: 0;
  }
  .stars {
    padding: 3px 2px;
    color: var(--gold-bright);
    font-size: 12px;
    letter-spacing: -1px;
  }
  .stars i {
    color: #5b5648;
    font-style: normal;
  }
  .better {
    margin-left: -5px;
    padding: 3px 2px;
    color: #5b5648;
    font-size: 14px;
    line-height: 1;
  }
  .better[aria-pressed='true'] {
    color: var(--gold-bright);
  }
  .chip .on .face {
    width: 19px;
    height: 19px;
  }
  .anyone {
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .step:hover,
  .better:hover,
  .on:hover .anyone,
  .stars:hover {
    color: #fff;
  }
  .chip .delta {
    font-size: var(--fs-caption);
  }
  .chip .dismiss {
    color: var(--muted);
  }
  /* With more of them, each says less. */
  .chips:has(> :nth-child(3)) .stars i,
  .chips:has(> :nth-child(5)) .delta,
  .chips:has(> :nth-child(5)) .chip > .name {
    display: none;
  }
</style>
