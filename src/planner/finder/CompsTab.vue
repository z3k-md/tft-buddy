<script setup lang="ts">
  // The Comps tab: the player's saved boards, then the ranked comps (compList.ts). Either
  // opens with a click.
  import { computed, nextTick, onBeforeUnmount, onDeactivated, ref, watch } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import { firstRows, headingOf, type CompList } from './compList';
  import type { EmblemFilter } from './emblemSplit';
  import type { ListedComp } from './listedComp';
  import { useGradual } from './gradual';
  import RankedComp from './RankedComp.vue';
  import SavedComp from './SavedComp.vue';
  import SectionHead from '../parts/SectionHead.vue';
  import type { Shown } from './shown';
  import { statsLine } from '../sample';
  import { useNow } from '../../ui/ago';
  import type { CompSort } from '../comps';
  import { termKey, unitsOf } from '../rules/terms';
  import type { StatsOverview, Term } from '../../contract';
  import { tips } from '../tips/tips';

  const props = defineProps<{
    index: CatalogIndex;
    comps: Shown<CompList>;
    question: readonly Term[];
    /** What placing average means, when it's not the pack's average. */
    par: number | null;
    inPlan: ReadonlyMap<string, number>;
    activeId: string;
    overview: StatsOverview | null;
  }>();
  const emit = defineEmits<{
    open: [planId: string];
    openComp: [comp: ListedComp];
    remove: [planId: string];
  }>();
  const { saved, sections, sort, sorts, sortBy, emblems, filterEmblems, markedId } = props.comps;

  const SORTS: Record<CompSort, [label: string, title: string]> = {
    avg_place: ['Avg', 'Average placement'],
    top4_rate: ['Top 4', 'Share of games placing 1st to 4th'],
    win_rate: ['Win', 'Share of games placing 1st'],
    count: ['Games', 'Ranked games'],
  };
  const FILTERS: Record<EmblemFilter, [label: string, next: EmblemFilter]> = {
    any: ['Any emblems', 'with'],
    with: ['With emblem', 'without'],
    without: ['No emblem', 'any'],
  };

  const searched = computed(() => new Set(unitsOf(props.question).map((u) => u.id)));
  const root = ref<HTMLElement | null>(null);
  /** The rows built so far; the pane around the tab is what scrolls. */
  const { limit, finish } = useGradual(
    () => [
      ...saved.value.map((p) => p.id),
      ...sections.value.flatMap((s) => s.comps.map((c) => c.id)),
    ],
    () => !root.value?.parentElement?.scrollTop
  );
  const savedBuilt = computed(() => saved.value.slice(0, limit.value));
  const sectionsBuilt = computed(() =>
    firstRows(sections.value, limit.value - savedBuilt.value.length)
  );
  watch(markedId, async (id) => {
    if (!id) return;
    // The keyboard can be on a row that isn't there yet.
    finish();
    await nextTick();
    root.value?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest' });
  });

  /** The saved board whose × was clicked once. */
  const deleting = ref<string | null>(null);
  let forget = 0;
  function letGo() {
    clearTimeout(forget);
    deleting.value = null;
  }
  onBeforeUnmount(letGo);
  onDeactivated(letGo);
  function remove(id: string) {
    const sure = deleting.value === id;
    letGo();
    if (sure) return emit('remove', id);
    deleting.value = id;
    forget = window.setTimeout(letGo, 2500);
  }

  const now = useNow();
  const source = computed(() => {
    const { pack, fetched_ms = null } = props.overview ?? {};
    return pack ? statsLine(pack, fetched_ms, now.value) : '';
  });
</script>

<template>
  <div ref="root">
    <template v-if="savedBuilt.length">
      <SectionHead title="Saved" />
      <SavedComp
        v-for="p in savedBuilt"
        :key="p.id"
        :index="index"
        :board="p"
        :searched="searched"
        :in-plan="inPlan"
        :active-id="activeId"
        :aria-current="markedId === p.id"
        @open="emit('open', p.id)"
      >
        <template #end>
          <button
            class="remove"
            :class="{ sure: deleting === p.id }"
            v-on="tips.label(deleting === p.id ? 'Click again to delete' : 'Delete')"
            :aria-label="`Delete ${p.name}`"
            @click.stop="remove(p.id)"
          >
            {{ deleting === p.id ? 'Delete?' : '×' }}
          </button>
        </template>
      </SavedComp>
    </template>
    <template v-for="(s, i) in sectionsBuilt" :key="s.without.map(termKey).join()">
      <SectionHead
        v-if="s.comps.length || emblems !== null"
        :title="headingOf(index, s.without, 'Ranked')"
      >
        <span v-if="!i" class="sorts">
          <button
            v-if="emblems"
            class="emblems"
            :class="{ on: emblems !== 'any' }"
            v-on="tips.label('Which of a comp\'s games count')"
            @click="filterEmblems(FILTERS[emblems][1])"
          >
            {{ FILTERS[emblems][0] }}
          </button>
          <button
            v-for="by in sorts"
            :key="by"
            :class="{ on: sort === by }"
            v-on="tips.label(SORTS[by][1])"
            :aria-pressed="sort === by"
            @click="sortBy(by)"
          >
            {{ SORTS[by][0] }}
          </button>
        </span>
      </SectionHead>
      <RankedComp
        v-for="c in s.comps"
        :key="c.id"
        :index="index"
        :comp="c"
        :sort="sort"
        :par="par"
        :searched="searched"
        :in-plan="inPlan"
        :overview="overview"
        :aria-current="markedId === c.id"
        @open="emit('openComp', c)"
      />
    </template>
    <p v-if="source && !question.length && limit === Infinity" class="source">{{ source }}</p>
  </div>
</template>

<style scoped>
  .sorts {
    display: flex;
    gap: 11px;
  }
  .sorts button,
  .remove {
    padding: 0;
    border: 0;
    background: none;
    color: var(--faint);
    font-size: var(--fs-caption);
    font-weight: 600;
  }
  .sorts button:hover {
    color: var(--text);
  }
  .sorts .on {
    color: var(--accent);
  }
  .emblems {
    margin-right: 8px;
  }
  .remove {
    min-width: 20px;
    height: 20px;
    font-size: 15px;
    line-height: 1;
  }
  .remove:hover {
    color: var(--text);
  }
  .remove.sure {
    padding: 0 6px;
    background: #4a2529;
    color: #ffaaa5;
    font-size: var(--fs-caption);
  }
  .source {
    margin: 12px 4px 0;
    color: var(--faint);
    font-size: var(--fs-caption);
  }
</style>
