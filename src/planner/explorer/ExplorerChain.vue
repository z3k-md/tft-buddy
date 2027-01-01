<script setup lang="ts">
  // Explorer's filters as a chain: a line from each to the next with an "and" on it, which a click
  // turns into an "or". Those an "or" joins are in one bracket. A card can be dragged to another
  // place, so that any two can be joined.
  import { computed, ref, watch } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import { brackets } from './cards';
  import ExplorerFilter from './ExplorerFilter.vue';
  import ExplorerWire from './ExplorerWire.vue';
  import type { Filters } from './filters';
  import { useCardDrag } from './useCardDrag';

  const props = defineProps<{
    index: CatalogIndex;
    filters: Filters;
  }>();
  const emit = defineEmits<{ pick: [at: number, opener: HTMLElement] }>();
  const { cards, join, flip, carry } = props.filters;
  const groups = computed(() => brackets(cards.value));

  const list = ref<HTMLElement | null>(null);
  const elements = () => [...(list.value?.querySelectorAll<HTMLElement>('.filter') ?? [])];
  const { carried, before, clicked, presses } = useCardDrag(cards, elements, carry);
  // What was just added is in sight, however many there are.
  watch(
    cards,
    (now, last) => {
      if (now.length > last.length) elements().at(-1)?.scrollIntoView({ block: 'nearest' });
    },
    { flush: 'post' }
  );
</script>

<template>
  <div ref="list" class="chain" @click.capture="clicked() || $event.stopPropagation()">
    <template v-for="group in groups" :key="group[0]">
      <ExplorerWire
        :gate="group[0] ? 'and' : null"
        :not="group.length === 1 && cards[group[0]].without"
        @join="join(group[0])"
        @flip="flip(group[0])"
      />
      <div :class="{ bracket: group.length > 1 }">
        <template v-for="(at, nth) in group" :key="at">
          <ExplorerWire
            v-if="group.length > 1"
            :gate="nth ? 'or' : null"
            :not="cards[at].without"
            @join="join(at)"
            @flip="flip(at)"
          />
          <ExplorerFilter
            :index="index"
            :filters="filters"
            :card="cards[at]"
            :at="at"
            :class="{
              carried: carried?.from === at,
              before: before === at,
              after: before === cards.length && at === cards.length - 1,
            }"
            :style="carried?.from === at ? { transform: `translateY(${carried.by}px)` } : undefined"
            v-on="presses(at)"
            @pick="(opener) => emit('pick', at, opener)"
          />
        </template>
      </div>
    </template>
  </div>
</template>

<style scoped>
  .chain {
    --either: #4fb6e8;
  }
  /* Those an "or" joins are one step of the chain. */
  .bracket {
    position: relative;
    padding: 8px 0 8px 13px;
  }
  .bracket::before {
    content: '';
    position: absolute;
    inset: 0 auto 0 0;
    width: 7px;
    border: 2px solid var(--either);
    border-right: 0;
    border-radius: 4px 0 0 4px;
  }
  .filter {
    position: relative;
  }
  .chain .carried {
    z-index: 2;
    background-color: #1a222e;
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.6);
    cursor: grabbing;
    pointer-events: none;
  }
  /* Where the dragged one would go. */
  .before::before,
  .after::after {
    content: '';
    position: absolute;
    z-index: 3;
    left: -1px;
    right: -1px;
    height: 3px;
    background: var(--gold-bright);
  }
  .before::before {
    top: -5px;
  }
  .after::after {
    bottom: -5px;
  }
</style>
