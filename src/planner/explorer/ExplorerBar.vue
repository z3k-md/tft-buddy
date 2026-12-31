<script setup lang="ts">
  // The search box over Explorer: what's typed becomes a filter, or another term of the one an "or"
  // was asked for.
  import { computed, ref } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import { MAX_FILTERS, type Explorer } from './explorer';
  import SearchBox from '../parts/SearchBox.vue';
  import TermIcon from '../parts/TermIcon.vue';
  import type { Term } from '../contract/statsTypes';
  import { termKey, termName } from '../terms';

  const props = defineProps<{
    index: CatalogIndex;
    explorer: Explorer;
    styleAt: (traitId: string, count: number) => number | null;
    naming: string | null;
  }>();
  const emit = defineEmits<{
    code: [code: string];
    named: [name: string | null];
  }>();
  const { text, hits, full, lit, into, take } = props.explorer;

  const placeholder = computed(() =>
    into.value === null ? 'Add a filter: champion, item, trait' : 'or…'
  );
  /** With a champion's star, unless it's the one a filter starts at. */
  function nameOf(term: Term) {
    const name = termName(props.index, term);
    if (term.kind !== 'unit' || term.star === 2) return name;
    return `${name} ${term.star}★+`;
  }
  const box = ref<InstanceType<typeof SearchBox> | null>(null);
  defineExpose({ input: computed(() => box.value?.input ?? null) });
</script>

<template>
  <div class="bar">
    <SearchBox
      ref="box"
      v-model="text"
      :placeholder="placeholder"
      :naming="naming"
      @code="(code) => emit('code', code)"
      @named="(name) => emit('named', name)"
    />
    <div v-if="text.trim() && naming === null" class="hits">
      <button
        v-for="(hit, i) in hits"
        :key="termKey(hit.term)"
        :aria-current="i === lit"
        @pointermove="lit = i"
        @click="take(hit)"
      >
        <TermIcon :index="index" :term="hit.term" :style-at="styleAt" />
        <span class="name">{{ nameOf(hit.term) }}</span>
        <span class="kind">{{ hit.kind }}</span>
        <kbd v-if="i === lit">↵</kbd>
      </button>
      <p v-if="!hits.length" class="muted">
        {{ full ? `${MAX_FILTERS} filters at most` : 'Nothing matches' }}
      </p>
    </div>
  </div>
</template>

<style scoped>
  .bar {
    position: relative;
    display: flex;
    flex: 0 1 660px;
    min-width: 0;
  }
  .bar :deep(.search) {
    flex: 1;
  }
  .hits {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    right: 0;
    z-index: 20;
    padding: 4px;
    border: 1px solid var(--gold-dark);
    background: #121923;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.55);
  }
  .hits button {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    height: 34px;
    padding: 0 8px;
    border: 0;
    background: none;
    text-align: left;
  }
  .hits button[aria-current='true'] {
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
  .kind {
    flex: 1;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  kbd {
    color: var(--muted);
    font-family: inherit;
    font-size: var(--fs-caption);
  }
  p {
    margin: 0;
    padding: 7px 8px;
    font-size: var(--fs-small);
  }
</style>
