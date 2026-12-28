<script setup lang="ts">
  // Explorer's search box: the terms as chips, each with what it changes, then what is typed with
  // the lit suggestion written out after it, and what the ranked boards with all of it average.
  import { computed, ref } from 'vue';
  import Average from './Average.vue';
  import type { CatalogIndex } from './catalog';
  import Delta from './Delta.vue';
  import EnterButtons from './EnterButtons.vue';
  import type { Explorer } from './explorer';
  import SearchBox from './SearchBox.vue';
  import { fmtCount } from './stats';
  import type { Term } from './statsTypes';
  import TermIcon from './TermIcon.vue';
  import { termKey, termName } from './terms';
  import { plural } from './messages';

  const props = defineProps<{
    index: CatalogIndex;
    explorer: Explorer;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{
    code: [code: string];
    /** The lit suggestion goes on the board. */
    add: [];
  }>();

  const {
    terms,
    text,
    reading,
    suggesting,
    lit,
    matches,
    answer,
    take,
    commit,
    drop,
    turn,
    gainOf,
  } = props.explorer;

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
  const hits = computed(() =>
    reading.value.hits.map((hit) => ({ ...hit, ...cut(hit.name), gain: gainOf(hit) }))
  );
  const lastWord = computed(() => text.value.trim().split(/\s+/).at(-1) ?? '');
  /** A hit's name, split around what was typed of it. */
  function cut(name: string) {
    const lower = name.toLowerCase();
    const whole = text.value.trim().toLowerCase();
    const typed = lower.includes(whole) ? whole : lastWord.value.toLowerCase();
    const at = lower.indexOf(typed);
    if (at < 0) return { before: name, match: '', after: '' };
    const end = at + typed.length;
    return { before: name.slice(0, at), match: name.slice(at, end), after: name.slice(end) };
  }
  /** The board can take the lit suggestion. */
  const adds = computed(() => {
    const term = reading.value.hits[lit.value]?.term;
    return term?.kind === 'unit' || (!!term && props.index.item(term.id)?.kind === 'emblem');
  });
  /** A suggestion clicked: with Ctrl, it's for the board, as with Enter. */
  function onHit(i: number, e: MouseEvent) {
    if (!e.ctrlKey && !e.metaKey) return take(reading.value.hits[i]);
    lit.value = i;
    emit('add');
  }
  /** What the lit suggestion adds to the text. */
  const ghost = computed(() => {
    const hit = suggesting.value ? reading.value.hits[lit.value] : undefined;
    if (!hit) return '';
    const { term } = hit;
    // "penta" goes on as "kill 3": the count can follow the name.
    const name =
      term.kind === 'trait' ? `${props.index.trait(term.id)?.name} ${term.count}` : hit.name;
    for (const typed of [text.value, lastWord.value])
      for (const whole of [name, hit.name])
        if (typed && whole.toLowerCase().startsWith(typed.toLowerCase()))
          return whole.slice(typed.length);
    return `  ${hit.name}`;
  });

  const box = ref<InstanceType<typeof SearchBox> | null>(null);
  defineExpose({ input: computed(() => box.value?.input ?? null) });
</script>

<template>
  <SearchBox
    ref="box"
    v-model="text"
    class="bar"
    :placeholder="terms.length ? 'and…' : 'A champion, item, component or trait'"
    :emblems="false"
    :trait="null"
    :naming="null"
    :ghost="ghost"
    @code="(code) => emit('code', code)"
  >
    <template #before>
      <span v-if="chips.length" class="chips">
        <span v-for="(c, i) in chips" :key="i" class="chip" :title="termName(index, c.term)">
          <TermIcon :index="index" :term="c.term" :style-at="styleAt" />
          <button
            v-if="c.term.kind === 'trait'"
            class="step"
            title="Next breakpoint (→)"
            @click="turn(i)"
          >
            {{ c.term.count }}<span class="name">&nbsp;{{ c.name }}</span>
          </button>
          <span v-else class="name">{{ c.name }}</span>
          <button
            v-if="c.term.kind === 'unit'"
            class="stars"
            :title="`${c.term.star} ${plural(c.term.star, 'star')} or better`"
            @click="turn(i)"
          >
            {{ '★'.repeat(c.term.star) }}<i>{{ '★'.repeat(3 - c.term.star) }}</i>
          </button>
          <Delta
            v-if="c.without !== undefined"
            :of="answer?.explored.average ?? null"
            :than="c.without"
          />
          <button
            class="dismiss"
            title="Remove"
            :aria-label="`Remove ${termName(index, c.term)}`"
            @click="drop(i)"
          >
            ×
          </button>
        </span>
      </span>
    </template>
    <template #after>
      <span v-if="answer && !matches && (terms.length || text)" class="sum">
        <Average :of="answer.explored.average" />
        <span class="muted"
          >{{ fmtCount(answer.explored.boards) }} {{ plural(answer.explored.boards, 'game') }}</span
        >
      </span>
    </template>
    <template #below>
      <div v-if="suggesting" class="menu">
        <button
          v-for="(h, i) in hits"
          :key="termKey(h.term)"
          class="hit"
          :aria-current="i === lit"
          @click="onHit(i, $event)"
        >
          <TermIcon :index="index" :term="h.term" :style-at="styleAt" />
          <span class="name"
            >{{ h.before }}<b>{{ h.match }}</b
            >{{ h.after }}</span
          >
          <Delta v-if="h.gain" :of="h.gain.average" :than="h.gain.without" />
          <span class="kind">{{ h.kind }}</span>
        </button>
        <EnterButtons
          v-if="hits.length"
          class="keys"
          :enter="{ label: 'Search', to: 'explorer' }"
          :across="{ label: 'Add to board', to: 'board', disabled: !adds }"
          @enter="commit"
          @across="emit('add')"
        />
        <div v-else class="none">Nothing called that</div>
      </div>
    </template>
  </SearchBox>
</template>

<style scoped>
  .bar {
    flex: 1 1 560px;
    z-index: 20;
  }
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
    min-width: 88px;
    height: 28px;
    padding: 0 7px 0 2px;
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    border: 1px solid var(--gold-line);
    border-radius: var(--radius);
    font-size: var(--fs-small);
    font-weight: 600;
    white-space: nowrap;
  }
  .chip:has(.stars) {
    flex-shrink: 1;
    min-width: 0;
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
  .step:hover,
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
  .chips:has(> :nth-child(5)) .delta {
    display: none;
  }
  .sum {
    display: flex;
    flex: none;
    align-items: baseline;
    gap: 9px;
    padding-left: 12px;
    border-left: 1px solid var(--gold-line);
  }
  .sum .average {
    font-size: 22px;
  }
  .muted,
  .kind,
  .none {
    color: var(--muted);
    font-size: var(--fs-caption);
    white-space: nowrap;
  }
  .menu {
    position: absolute;
    top: 43px;
    left: 0;
    width: min(420px, 100%);
    padding: 4px;
    background: #0b1017;
    border: 1px solid var(--accent);
    box-shadow: 0 14px 34px rgba(0, 0, 0, 0.65);
  }
  .hit {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    height: 36px;
    padding: 0 9px;
    text-align: left;
  }
  .hit .face {
    width: 26px;
    height: 26px;
    border-width: 1px;
  }
  .hit .hex {
    --s: 24px;
  }
  .hit .name {
    flex: 1;
    font-weight: 500;
    white-space: pre;
  }
  .hit .name b {
    color: var(--gold-bright);
  }
  .hit .kind {
    width: 74px;
    text-align: right;
  }
  .hit:hover {
    background: var(--hover);
  }
  .hit[aria-current='true'] {
    background: color-mix(in srgb, var(--accent) 17%, transparent);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .keys {
    padding: 6px 5px 5px;
  }
  .none {
    padding: 9px;
  }
</style>
