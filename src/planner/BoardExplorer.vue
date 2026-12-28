<script setup lang="ts">
  // Explorer's page: what the ranked boards with everything in its bar have in common
  // (explorer.ts). The bar keeps the keyboard. Everything fits the panel: the lists at the foot give
  // up rows when there's more above them, and an open comp takes what room it needs.
  import { computed, nextTick, onActivated, ref, watch } from 'vue';
  import Average from './Average.vue';
  import type { CatalogIndex } from './catalog';
  import Delta from './Delta.vue';
  import ExplorerComp from './ExplorerComp.vue';
  import ExplorerSummary from './ExplorerSummary.vue';
  import type { Explorer } from './explorer';
  import Face from './Face.vue';
  import { fmtCount, fmtShare } from './stats';
  import type { CompRow, Term } from './statsTypes';
  import TermIcon from './TermIcon.vue';
  import { termKey, termName, unitTerm, itemTerm } from './terms';

  const props = defineProps<{
    index: CatalogIndex;
    explorer: Explorer;
    /** Where the ranked boards are from. */
    source: string | null;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{ copy: [comp: CompRow] }>();

  const { answer, matches, marked, error, busy, retry, openRow, toggleRow, toggle, take, gainOf } =
    props.explorer;

  const groups = computed(() => {
    let nth = 0;
    return (answer.value?.explored.comps ?? []).map((g) => {
      const gone = g.without.map((at) => termName(props.index, answer.value!.terms[at]));
      return {
        title: gone.length ? `Without ${gone.join(' + ')}` : 'Comps',
        average: g.average,
        rows: g.rows.map((row) => ({ row, nth: nth++ })),
      };
    });
  });
  /** What goes with the terms, as rows of one kind. */
  const lists = computed(() => {
    const e = answer.value?.explored;
    if (!e) return [];
    const row = (
      term: Term,
      of: { average: number | null; boards: number },
      by?: string | null
    ) => ({
      term,
      by,
      name: term.kind === 'trait' ? props.index.trait(term.id)?.name : props.index.nameOf(term.id),
      average: of.average,
      share: of.boards / Math.max(1, e.boards),
    });
    const all = [
      { title: 'Champions', rows: e.units.map((u) => row(unitTerm(props.index, u.unit_id), u)) },
      {
        title: 'Items',
        rows: e.items.map((i) => row(itemTerm(props.index, i.item_id), i, i.holder)),
      },
      {
        title: 'Traits',
        rows: e.traits.map((t) => row({ kind: 'trait', id: t.trait_id, count: t.count }, t)),
      },
    ];
    return all.filter((l) => l.rows.length);
  });
  const empty = computed(() => !groups.value.length && !lists.value.length);

  // -------------------------------------------------------------------------------------------
  // Fitting the panel.

  /** Rows a list shows at most, and at least while no comp is open. */
  const ROWS = 5;
  const FEWEST = 2;
  const page = ref<HTMLElement | null>(null);
  const listed = ref(ROWS);
  /** Comps left out, from the last. */
  const cut = ref(0);
  const cutRows = computed(() => {
    const rows = groups.value.flatMap((g) => g.rows).filter((r) => r.row !== openRow.value);
    return new Set(rows.slice(rows.length - cut.value).map((r) => r.nth));
  });
  async function fit() {
    const over = async () => {
      await nextTick();
      return page.value ? page.value.scrollHeight - page.value.clientHeight : 0;
    };
    listed.value = ROWS;
    cut.value = 0;
    while ((await over()) > 0 && listed.value > FEWEST) listed.value--;
    if (!openRow.value) return;
    if ((await over()) > 0) listed.value = 0;
    while ((await over()) > 0 && cutRows.value.size === cut.value) cut.value++;
  }
  watch([answer, openRow, matches], fit, { flush: 'post' });
  onActivated(fit);
</script>

<template>
  <section class="explorer" aria-label="Explorer">
    <div v-if="matches" class="page">
      <div v-if="matches.length" class="box">
        <button
          v-for="(h, i) in matches"
          :key="termKey(h.term)"
          class="match"
          :class="{ marked: i === marked }"
          @click="take(h)"
        >
          <TermIcon :index="index" :term="h.term" :style-at="styleAt" />
          <span class="name">{{ h.name }}</span>
          <template v-if="gainOf(h)">
            <Average :of="gainOf(h)!.average" />
            <Delta :of="gainOf(h)!.average" :than="gainOf(h)!.without" />
            <span class="muted">{{ fmtCount(gainOf(h)!.boards) }} games</span>
          </template>
        </button>
      </div>
      <div v-else class="message">Nothing matches</div>
    </div>
    <div v-else-if="error" class="message" role="alert">
      <b>{{ error }}</b>
      <button @click="retry">Retry</button>
    </div>
    <div v-else-if="answer && empty" class="message">No boards have all of that</div>
    <div v-else-if="answer" ref="page" class="page" :aria-busy="busy">
      <ExplorerSummary
        :index="index"
        :explored="answer.explored"
        :terms="answer.terms"
        :style-at="styleAt"
        @toggle="toggle"
      />
      <section v-if="groups.length" class="box">
        <div v-for="g in groups" :key="g.title" class="group">
          <div class="head">
            <h3>{{ g.title }}</h3>
            <span>Games</span>
          </div>
          <ExplorerComp
            v-for="{ row, nth } in g.rows.filter((r) => !cutRows.has(r.nth))"
            :key="nth"
            :index="index"
            :row="row"
            :than="g.average"
            :terms="answer.terms"
            :hexes="answer.hexes.get(row) ?? []"
            :open="row === openRow"
            :marked="nth === marked"
            :style-at="styleAt"
            @toggle="toggleRow(row)"
            @copy="emit('copy', row)"
          />
        </div>
      </section>
      <div v-if="listed && lists.length" class="lists">
        <section v-for="l in lists" :key="l.title" class="box">
          <div class="head">
            <h3>{{ l.title }}</h3>
            <span class="delta">Delta</span>
            <span class="share">Boards</span>
          </div>
          <button
            v-for="r in l.rows.slice(0, listed)"
            :key="termKey(r.term)"
            class="with"
            @click="toggle(r.term)"
          >
            <TermIcon :index="index" :term="r.term" :style-at="styleAt" />
            <span class="name">{{ r.name }}</span>
            <Face v-if="r.by" :id="r.by" :index="index" class="by" />
            <Delta :of="r.average" :than="answer.explored.average" />
            <span class="share">{{ fmtShare(r.share) }}</span>
          </button>
        </section>
      </div>
    </div>
    <footer v-if="source">{{ source }}</footer>
  </section>
</template>

<style scoped>
  .explorer {
    display: flex;
    grid-row: 2;
    grid-column: 1/-1;
    flex-direction: column;
    min-height: 0;
    font-variant-numeric: tabular-nums;
  }
  .page {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 9px;
    min-height: 0;
    padding: 11px 16px 4px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  /* Only an answer that takes a while dims the last one. */
  .page[aria-busy='true'] {
    opacity: 0.5;
    transition: opacity 0s 0.25s;
  }
  .explorer :deep(.box) {
    flex: none;
    min-width: 0;
    padding: 8px 12px;
    background: rgba(5, 9, 14, 0.55);
    border: 1px solid var(--gold-line);
    border-radius: var(--radius);
  }
  .explorer :deep(h3) {
    margin: 0;
    overflow: hidden;
    color: var(--accent);
    font-family: var(--display);
    font-size: 12.5px;
    font-weight: 700;
    line-height: 1.2;
    letter-spacing: 0.05em;
    text-overflow: ellipsis;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .explorer :deep(.bit),
  .match,
  .with {
    padding: 0;
    background: none;
    border: 0;
  }
  .explorer :deep(.muted) {
    font-size: var(--fs-caption);
    white-space: nowrap;
  }
  .group + .group {
    margin-top: 9px;
  }
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    height: 19px;
    color: var(--faint);
    font-size: var(--fs-caption);
  }
  .group .head {
    padding-right: 26px;
  }
  .lists {
    display: grid;
    flex: none;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 9px;
  }
  .lists .head {
    gap: 9px;
  }
  .lists h3 {
    flex: 1;
  }
  .match,
  .with {
    display: flex;
    align-items: center;
    gap: 9px;
    width: calc(100% + 12px);
    height: 26px;
    margin: 0 -6px;
    padding: 0 6px;
    text-align: left;
  }
  .match {
    height: 38px;
  }
  .match:hover,
  .match.marked,
  .with:hover {
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .match.marked {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .with .face {
    width: 22px;
    height: 22px;
    border-width: 1px;
  }
  .with .hex {
    --s: 19px;
    margin: 0 1.5px;
  }
  .with .by {
    width: 19px;
    height: 19px;
  }
  .match .average {
    font-size: 19px;
  }
  .match .muted {
    width: 110px;
  }
  .match .muted,
  .delta,
  .share {
    text-align: right;
  }
  .delta,
  .share {
    width: 44px;
  }
  .with .share {
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  footer {
    flex: none;
    padding: 0 16px 9px;
    color: var(--faint);
    font-size: var(--fs-caption);
  }
  .message {
    display: grid;
    gap: 12px;
    margin: auto;
    color: var(--muted);
    text-align: center;
  }
  .message b {
    color: var(--text);
  }
</style>
