<script setup lang="ts">
  // A ranked comp tried on the board (preview.ts): its champions with the items they hold best,
  // those the player's own board has ticked, at each level it's played at, and what changes it. A
  // click on an emblem, a swap or a champion who joins puts it on the board; another takes it off.
  import { computed, ref } from 'vue';
  import Average from './Average.vue';
  import type { CatalogIndex } from './catalog';
  import { toggleAdd, toggleEmblem, toggleSwap } from './comp';
  import Face from './Face.vue';
  import HexBoard from './HexBoard.vue';
  import LevelGrid from './LevelGrid.vue';
  import { columnOf, LEVELS } from './levels';
  import { plural } from './messages';
  import type { Preview } from './preview';
  import SectionHead from './SectionHead.vue';
  import { fmtCount, fmtDelta, fmtShare, tone } from './stats';
  import type { CompSwap } from './statsTypes';
  import { tallyTraits, type Stars } from './tally';
  import TraitColumn from './TraitColumn.vue';

  const props = defineProps<{
    index: CatalogIndex;
    preview: Preview;
    /** The champions on the player's own board. */
    mine: ReadonlyMap<string, number>;
    /** The champions the player has. */
    held: Stars;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{
    /** The comp becomes a board. */
    keep: [];
    /** Back to the boards. */
    back: [];
    /** A champion clicked. */
    ask: [unitId: string];
    askTrait: [traitId: string, count: number];
  }>();
  const { comp, levels, level, pickLevel, picks, view, grid, error, busy, retry } = props.preview;
  const { units, team, bonus } = props.preview;

  const tallies = computed(() =>
    tallyTraits(props.index, units.value, bonus.value, props.styleAt, props.held)
  );
  const hovered = ref<string | null>(null);
  const highlight = computed(
    () => tallies.value.find((t) => t.trait.id === hovered.value)?.contributors ?? null
  );

  const average = computed(() => (view.value ? view.value.avg_place : comp.value!.avg_place));
  const games = computed(() => view.value?.games ?? comp.value!.count);
  const shared = computed(() => team.value.unit_ids.filter((id) => props.mine.has(id)).length);

  /** The level each column's board is at, if it has one. */
  const columns = computed(() =>
    LEVELS.map((_, at) => levels.value.find((l) => columnOf(l) === at))
  );
  const heads = computed(() => {
    const all = grid.value?.all ?? [];
    const games = all.reduce((sum, cell) => sum + cell.boards, 0);
    return columns.value.map((l, at) => ({
      on: l !== undefined && l === level.value,
      disabled: l === undefined,
      note: all[at] && fmtShare(all[at].boards / Math.max(1, games)),
    }));
  });
  const pickColumn = (at: number) => {
    const to = columns.value[at];
    if (to !== undefined) pickLevel(to);
  };

  const about = (id: string, n: number) =>
    `${props.index.nameOf(id)} · ${fmtCount(n)} ${plural(n, 'game')}`;
  const swapped = (s: CompSwap) =>
    picks.value.swap?.out === s.out && picks.value.swap.into === s.into;
  const change = (d: number | null) => (d === null ? '–' : fmtDelta(d));
</script>

<template>
  <div class="board-row">
    <TraitColumn
      :tallies="tallies"
      :pinned="null"
      @hover="(id) => (hovered = id)"
      @pin="(id) => emit('askTrait', id, tallies.find((t) => t.trait.id === id)?.count ?? 0)"
    />
    <div class="board-col">
      <div class="tools">
        <button class="keep" @click="emit('keep')">Open in tab <kbd>↵</kbd></button>
        <button @click="emit('back')">Back <kbd>Esc</kbd></button>
      </div>
      <HexBoard
        :index="index"
        :units="units"
        :summons="[]"
        :tallies="tallies"
        :highlight="highlight"
        :selected="team.added"
        :items="team.items"
        :owned="mine"
        fixed
        @select="(i) => emit('ask', units[i].unit_id)"
      />
      <LevelGrid
        v-if="grid"
        class="by-level"
        :grid="grid"
        :heads="heads"
        fixed
        @level="pickColumn"
      />
      <div class="foot" :class="{ slim: grid }">
        <span v-if="levels.length && !grid" class="levels" role="radiogroup" aria-label="Level">
          Level
          <button
            v-for="l in levels"
            :key="l"
            role="radio"
            :aria-checked="level === l"
            @click="pickLevel(l)"
          >
            {{ l }}
          </button>
        </span>
        <span class="sum" title="Ranked games with exactly this board">
          <Average :of="average" />
          {{ fmtCount(games, true) }} {{ plural(games, 'game') }}
        </span>
        <span v-if="mine.size" class="shared"
          ><b>{{ shared }}</b> of {{ team.unit_ids.length }} on your board</span
        >
      </div>
      <div v-if="error" class="message" role="alert">
        {{ error }} <button @click="retry">Retry</button>
      </div>
      <div v-else-if="view" class="changes" :aria-busy="busy">
        <div v-if="view.emblems.length" class="emblems">
          <SectionHead title="Emblems" />
          <button
            v-for="e in view.emblems"
            :key="e.item_id"
            class="pick"
            :aria-pressed="picks.emblem === e.item_id"
            :title="about(e.item_id, e.games)"
            @click="picks = toggleEmblem(picks, e.item_id)"
          >
            <Face :id="e.item_id" :index="index" />
            <span class="name">{{ index.shortNameOf(e.item_id) }}</span>
            <Face v-if="e.holders[0]" :id="e.holders[0].unit_id" :index="index" class="holder" />
            <b :class="tone(e.delta ?? 0)">{{ change(e.delta) }}</b>
          </button>
        </div>
        <div v-if="view.adds.length">
          <template v-for="(list, at) in view.adds" :key="list.size">
            <SectionHead :title="`${list.size}th unit`" />
            <button
              v-for="u in list.units"
              :key="u.unit_id"
              class="pick"
              :aria-pressed="list.picked === u.unit_id"
              :title="`${about(u.unit_id, u.games)} · ${fmtShare(u.share)}`"
              @click="picks = toggleAdd(picks, view!.adds, at, u.unit_id)"
            >
              <Face :id="u.unit_id" :index="index" />
              <span class="name">{{ index.nameOf(u.unit_id) }}</span>
              <b :class="tone(u.delta ?? 0)">{{ change(u.delta) }}</b>
            </button>
          </template>
        </div>
        <div v-if="view.swaps.length">
          <SectionHead title="Swaps" />
          <button
            v-for="s in view.swaps"
            :key="s.out + s.into"
            class="pick"
            :aria-pressed="swapped(s)"
            :aria-label="`${index.nameOf(s.into)} for ${index.nameOf(s.out)}`"
            :title="about(s.into, s.games)"
            @click="picks = toggleSwap(picks, s)"
          >
            <Face :id="s.out" :index="index" />
            <span class="arrow" aria-hidden="true">→</span>
            <Face :id="s.into" :index="index" />
            <span class="name" />
            <b :class="tone(s.delta ?? 0)">{{ change(s.delta) }}</b>
          </button>
        </div>
      </div>
      <div v-if="view?.components.length" class="components" title="Components a board uses">
        <span v-for="c in view.components.slice(0, 9)" :key="c.item_id">
          <Face :id="c.item_id" :index="index" />{{ c.per_board.toFixed(1) }}
        </span>
      </div>
    </div>
  </div>
</template>

<style scoped>
  .board-col {
    font-variant-numeric: tabular-nums;
  }
  .tools {
    flex: none;
    display: flex;
    gap: 6px;
    margin-bottom: 8px;
  }
  .tools button {
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--ctl);
    border-color: var(--gold-dark);
    background: none;
    color: var(--accent);
    font-size: var(--fs-small);
    font-weight: 600;
    white-space: nowrap;
  }
  .tools button:hover {
    color: var(--gold-bright);
  }
  .tools .keep {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .tools .keep:hover {
    background: var(--gold-bright);
    color: var(--accent-ink);
  }
  .tools kbd {
    padding: 0 5px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.08);
    font-family: inherit;
    font-size: var(--fs-caption);
  }
  .tools .keep kbd {
    background: rgba(0, 0, 0, 0.18);
  }
  .by-level {
    margin-top: 12px;
  }
  .foot {
    flex: none;
    display: flex;
    align-items: center;
    gap: 18px;
    height: 40px;
    margin-top: 14px;
    padding: 0 12px;
    border: 1px solid var(--line);
    background: rgba(4, 7, 11, 0.35);
    color: var(--muted);
    font-size: var(--fs-small);
    white-space: nowrap;
  }
  .foot.slim {
    height: 32px;
    margin-top: 0;
    padding: 0 2px;
    border: 0;
    background: none;
  }
  .levels {
    display: flex;
    align-items: center;
  }
  .levels button {
    width: 32px;
    height: 28px;
    margin-right: -1px;
    padding: 0;
    border-color: var(--gold-line);
    border-radius: 0;
    background: none;
    font-weight: 600;
  }
  .levels button:first-of-type {
    margin-left: 10px;
  }
  .levels [aria-checked='true'] {
    background: color-mix(in srgb, var(--accent) 22%, transparent);
    color: var(--gold-bright);
  }
  .sum {
    display: flex;
    align-items: baseline;
    gap: 7px;
  }
  .sum .average {
    font-size: 20px;
  }
  .shared {
    margin-left: auto;
  }
  .shared b {
    color: var(--picked);
    font-size: 20px;
    line-height: 1;
  }
  .slim + .changes {
    margin-top: 0;
  }
  .changes {
    flex: 1;
    display: grid;
    grid-auto-columns: minmax(0, 1fr);
    grid-auto-flow: column;
    align-content: start;
    gap: 14px;
    min-height: 0;
    margin-top: 8px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  /* Only an answer that takes a while dims the last one. */
  .changes[aria-busy='true'] {
    opacity: 0.5;
    transition: opacity 0s 0.25s;
  }
  .pick {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    height: 32px;
    padding: 0 6px 0 3px;
    border-color: transparent;
    border-bottom-color: color-mix(in srgb, var(--line) 60%, transparent);
    background: none;
    font-size: var(--fs-small);
    text-align: left;
  }
  .pick:hover {
    background: var(--hover);
  }
  .pick[aria-pressed='true'] {
    border-color: var(--picked);
    background: rgba(31, 229, 229, 0.09);
  }
  .pick .face {
    width: 24px;
    height: 24px;
  }
  .pick .holder {
    width: 20px;
    height: 20px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .arrow {
    color: var(--muted);
  }
  .components {
    flex: none;
    display: flex;
    justify-content: space-between;
    margin-top: 8px;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .components span {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .components .face {
    width: 22px;
    height: 22px;
    border-width: 1px;
  }
  .message {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px 4px;
    color: var(--muted);
  }
</style>
