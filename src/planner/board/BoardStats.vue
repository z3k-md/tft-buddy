<script setup lang="ts">
  // Under the board: how it placed by final level, and what would change it (breakdown.ts). A click
  // on any of it changes the board, which undo takes back: a level puts its usual board up, an
  // emblem is counted or let go, a champion joins or takes another's place.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import Face from '../parts/Face.vue';
  import LevelGrid from '../parts/LevelGrid.vue';
  import { columnOf } from '../levels';
  import { fmtCount, fmtDelta, fmtShare, plural } from '../../ui/numbers';
  import type { PlanView } from '../planView';
  import SectionHead from '../parts/SectionHead.vue';
  import { tone } from '../../ui/colours';
  import type { Breakdown } from '../../contract';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    breakdown: Breakdown;
    actions: PlanActions;
  }>();
  const { addUnit, adjustEmblem, fill, replaceUnit } = props.actions;

  /** As many as fit under the board. */
  const ROWS = 4;
  /** The most team slots a board can fill; Baron Nashor takes two. */
  const LARGEST_TEAM = 10;

  const grid = computed(() => ({ unit_id: null, all: props.breakdown.levels, stars: [] }));
  const heads = computed(() => {
    const { levels } = props.breakdown;
    const games = levels.reduce((sum, l) => sum + l.boards, 0);
    const own = columnOf(props.plan.teamSize);
    return levels.map((l, at) => ({
      on: at === own,
      disabled: !l.unit_ids.length,
      note: fmtShare(l.boards / Math.max(1, games)),
    }));
  });

  const emblems = computed(() =>
    props.breakdown.emblems.slice(0, ROWS).flatMap((e) => {
      const trait = props.index.item(e.item_id)?.grants_trait;
      return trait ? [{ ...e, trait, on: !!props.plan.byTrait.get(trait)?.bonus }] : [];
    })
  );
  const about = (id: string, games: number) =>
    `${props.index.nameOf(id)} · ${fmtCount(games)} ${plural(games, 'game')}`;
</script>

<template>
  <div class="board-stats">
    <LevelGrid :grid="grid" :heads="heads" @level="(at) => fill(breakdown.levels[at].unit_ids)" />
    <div class="changes">
      <div v-if="emblems.length" class="emblems">
        <SectionHead title="Emblems" />
        <button
          v-for="e in emblems"
          :key="e.item_id"
          class="pick"
          :aria-pressed="e.on"
          @click="adjustEmblem(e.trait, !e.on)"
        >
          <Face :id="e.item_id" :index="index" :games="e.games" />
          <span class="name">{{ index.shortNameOf(e.item_id) }}</span>
          <Face v-if="e.holder" :id="e.holder" :index="index" class="holder" />
          <b :class="tone(e.delta)">{{ fmtDelta(e.delta) }}</b>
        </button>
      </div>
      <div v-if="breakdown.joins.length && plan.teamSize < LARGEST_TEAM">
        <SectionHead :title="`${plan.units.length + 1}th unit`" />
        <button
          v-for="u in breakdown.joins.slice(0, ROWS)"
          :key="u.unit_id"
          class="pick"
          :title="about(u.unit_id, u.games)"
          @click="addUnit(u.unit_id)"
        >
          <Face :id="u.unit_id" :index="index" />
          <span class="name">{{ index.nameOf(u.unit_id) }}</span>
          <b :class="tone(u.delta)">{{ fmtDelta(u.delta) }}</b>
        </button>
      </div>
      <div v-if="breakdown.swaps.length" class="swaps">
        <SectionHead title="Swaps" />
        <button
          v-for="s in breakdown.swaps.slice(0, ROWS)"
          :key="s.out + s.into"
          class="pick"
          :aria-label="`${index.nameOf(s.into)} for ${index.nameOf(s.out)}`"
          :title="about(s.into, s.games)"
          @click="replaceUnit(s.out, s.into)"
        >
          <Face :id="s.out" :index="index" />
          <span class="arrow" aria-hidden="true">→</span>
          <Face :id="s.into" :index="index" />
          <span class="name" />
          <b :class="tone(s.delta)">{{ fmtDelta(s.delta) }}</b>
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
  .board-stats {
    flex: 1;
    min-height: 0;
    margin-top: 10px;
    overflow: hidden;
    font-variant-numeric: tabular-nums;
  }
  /* The last board's, which can't be clicked until this one's is here; only a slow one dims it. */
  .board-stats[aria-busy='true'] {
    opacity: 0.5;
    transition: opacity 0s 0.25s;
  }
  .changes {
    display: flex;
    gap: 14px;
    margin-top: 6px;
  }
  /* By what their rows need: an emblem's has its holder, a swap's no names. */
  .changes > div {
    flex: 1 1 0;
    min-width: 0;
  }
  .changes > .emblems {
    flex-grow: 1.25;
  }
  .changes > .swaps {
    flex-grow: 0.75;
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
</style>
