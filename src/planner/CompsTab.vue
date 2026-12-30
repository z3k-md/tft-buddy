<script setup lang="ts">
  // The Comps tab: the player's saved boards, then the ranked comps (compList.ts). A saved board
  // opens; a ranked comp is tried on the board first.
  import { computed, nextTick, onBeforeUnmount, onDeactivated, ref, watch } from 'vue';
  import type { CatalogIndex } from './catalog';
  import type { EmblemFilter } from './comp';
  import type { CompList, ListedComp } from './compList';
  import CompRow from './CompRow.vue';
  import Glyph from './Glyph.vue';
  import { firstRows, useGradual } from './gradual';
  import { plural } from './messages';
  import { planFaces } from './plans';
  import SectionHead from './SectionHead.vue';
  import type { Shown } from './shown';
  import { fmtAvg, fmtCount, grade, statsLine, useNow, type CompSort } from './stats';
  import type { StatsOverview, Term } from './statsTypes';

  const props = defineProps<{
    index: CatalogIndex;
    comps: Shown<CompList>;
    question: readonly Term[];
    /** What placing average means, when it's not the pack's average. */
    par: number | null;
    inPlan: ReadonlyMap<string, number>;
    activeId: string;
    previewed: string | null;
    overview: StatsOverview | null;
  }>();
  const emit = defineEmits<{
    open: [planId: string];
    preview: [comp: ListedComp];
    remove: [planId: string];
  }>();
  const { saved, sections, sort, sorts, sortBy, emblems, filterEmblems, marked } = props.comps;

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
  const percent = (rate: number) => `${Math.round(rate * 100)}%`;
  /** The number a row leads with: the one they're sorted by, or the average. */
  function lead(c: ListedComp): { text: string; class: string } {
    const by = sort.value === 'count' ? 'avg_place' : sort.value;
    const value = c[by] ?? c.avg_place;
    const than = props.par === null ? props.overview?.pack?.average : { avg_place: props.par };
    return {
      text: by === 'avg_place' ? fmtAvg(value) : percent(value),
      class: grade(by, value, than),
    };
  }

  const searched = computed(
    () => new Set(props.question.flatMap((t) => (t.kind === 'unit' ? [t.id] : [])))
  );
  const markedId = computed(() => {
    const row = marked.value;
    return row && ('board' in row ? row.board.id : row.comp.id);
  });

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
      <CompRow
        v-for="p in savedBuilt"
        :key="p.id"
        :index="index"
        :name="p.name"
        :unit-ids="planFaces(index, p)"
        :searched="searched"
        :in-plan="inPlan"
        :note="
          p.id === activeId ? 'Open' : `${p.unit_ids.length} ${plural(p.unit_ids.length, 'unit')}`
        "
        :aria-current="markedId === p.id"
        @open="emit('open', p.id)"
      >
        <Glyph name="star" class="star" />
        <template #end>
          <button
            class="remove"
            :class="{ sure: deleting === p.id }"
            :title="deleting === p.id ? 'Click again to delete' : 'Delete'"
            :aria-label="`Delete ${p.name}`"
            @click.stop="remove(p.id)"
          >
            {{ deleting === p.id ? 'Delete?' : '×' }}
          </button>
        </template>
      </CompRow>
    </template>
    <template v-for="(s, i) in sectionsBuilt" :key="s.title">
      <SectionHead v-if="s.comps.length || emblems !== null" :title="s.title">
        <span v-if="!i" class="sorts">
          <button
            v-if="emblems"
            class="emblems"
            :class="{ on: emblems !== 'any' }"
            title="Which of a comp's games count"
            @click="filterEmblems(FILTERS[emblems][1])"
          >
            {{ FILTERS[emblems][0] }}
          </button>
          <button
            v-for="by in sorts"
            :key="by"
            :class="{ on: sort === by }"
            :title="SORTS[by][1]"
            :aria-pressed="sort === by"
            @click="sortBy(by)"
          >
            {{ SORTS[by][0] }}
          </button>
        </span>
      </SectionHead>
      <CompRow
        v-for="c in s.comps"
        :key="c.id"
        :index="index"
        :name="c.name"
        :unit-ids="c.unit_ids"
        :searched="searched"
        :in-plan="inPlan"
        :note="fmtCount(c.count, true)"
        :title="`${fmtCount(c.count)} games`"
        :class="{ thin: c.thin }"
        :aria-current="markedId === c.id || previewed === c.id"
        @open="emit('preview', c)"
      >
        <b :class="lead(c).class">{{ lead(c).text }}</b>
      </CompRow>
    </template>
    <p v-if="source && !question.length && limit === Infinity" class="source">{{ source }}</p>
  </div>
</template>

<style scoped>
  .thin {
    opacity: 0.5;
  }
  .star {
    width: 17px;
    height: 17px;
    color: var(--accent);
  }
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
