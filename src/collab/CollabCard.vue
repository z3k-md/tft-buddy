<script setup lang="ts">
  // The Collab badge's card: this match's Collab champions, how the boards that got late with them
  // placed against the others, and the boards to end on with Sona, the group's champions ringed. It
  // opens beside the badge, towards the middle of the game. Mount it in a container that covers the
  // game.
  import { computed } from 'vue';
  import { useIcons } from '../art';
  import Art from '../ui/Art.vue';
  import { costVar } from '../planner/catalog';
  import { fmtShare } from '../planner/stats';
  import { top2, versus } from './shares';
  import type { CollabCard } from '../contract';

  const props = defineProps<{ card: CollabCard | null }>();
  const icons = useIcons();
  const pct = (share: number) => `${share * 100}%`;
  const place = computed(() => {
    if (!props.card) return {};
    const { x, y, w, h } = props.card;
    return {
      ...(x + w / 2 < 0.5 ? { left: pct(x) } : { right: pct(1 - x - w) }),
      ...(y + h / 2 < 0.5 ? { top: pct(y + h) } : { bottom: pct(1 - y) }),
    };
  });
  /** The placements as bars, the tallest full. */
  const bars = computed(() => {
    const places = props.card?.badge.late?.collab ?? [];
    const most = Math.max(...places);
    return places.map((share) => share / most);
  });
  const rows = computed(() => {
    const late = props.card?.badge.late;
    if (!late) return [];
    const { collab, others } = late;
    return [
      {
        name: 'Collab',
        cells: [
          { share: top2(collab), tone: versus(top2(collab), top2(others)) },
          { share: collab[0], tone: versus(collab[0], others[0]) },
        ],
      },
      {
        name: 'Others',
        cells: [top2(others), others[0]].map((share) => ({ share, tone: 'muted' })),
      },
    ];
  });
</script>

<template>
  <div class="area" aria-hidden="true">
    <div v-if="card" class="card" :style="place">
      <div class="title">Collab</div>
      <div class="units">
        <div
          v-for="u in card.badge.units"
          :key="u.unit_id"
          class="unit"
          :style="{ '--c': costVar(u.cost) }"
        >
          <Art :src="icons.unit(u.unit_id, null)" :label="u.name" />
        </div>
      </div>
      <div v-if="rows.length" class="late">
        <div class="places">
          <div v-for="(tall, i) in bars" :key="i" class="place" :class="{ top: i < 2 }">
            <span class="bar" :style="{ '--tall': tall }" />{{ i + 1 }}
          </div>
        </div>
        <div class="table">
          <span class="label">Level 9+</span><span class="label num">Top 2</span
          ><span class="label num">1st</span>
          <template v-for="row in rows" :key="row.name">
            <span>{{ row.name }}</span>
            <b v-for="(cell, i) in row.cells" :key="i" class="num" :class="cell.tone">{{
              fmtShare(cell.share)
            }}</b>
          </template>
        </div>
      </div>
      <div v-if="card.badge.finishes.length" class="finishes">
        <span class="label">Top 2</span><span class="label">With Sona</span>
        <template v-for="(finish, i) in card.badge.finishes" :key="i">
          <b>{{ fmtShare(finish.top2) }}</b>
          <div class="team">
            <div
              v-for="u in finish.units"
              :key="u.unit_id"
              class="unit"
              :class="{ grouped: u.grouped }"
              :style="{ '--c': costVar(u.cost) }"
            >
              <Art :src="icons.unit(u.unit_id, null)" :label="u.name" />
            </div>
          </div>
        </template>
      </div>
    </div>
  </div>
</template>

<style scoped>
  .area {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    /* Pixels of a 1440-tall game. */
    container-type: size;
    --u: calc(100cqh / 1440);
  }

  .card {
    position: absolute;
    margin: calc(var(--u) * 8) 0;
    padding: calc(var(--u) * 14) calc(var(--u) * 16);
    background: rgba(12, 17, 24, 0.94);
    border: calc(var(--u) * 2) solid var(--gold-dark);
    border-radius: var(--radius);
    white-space: nowrap;
  }

  .title {
    margin-bottom: calc(var(--u) * 10);
    font-size: calc(var(--u) * 22);
    font-weight: 600;
    line-height: 1.1;
  }

  .units {
    display: flex;
    gap: calc(var(--u) * 7);
  }

  .unit {
    width: calc(var(--u) * 58);
    height: calc(var(--u) * 58);
    overflow: hidden;
    border: calc(var(--u) * 3) solid var(--c);
    background: #000;
    font-size: calc(var(--u) * 22);
  }

  .late {
    display: flex;
    align-items: flex-end;
    gap: calc(var(--u) * 26);
    margin-top: calc(var(--u) * 16);
  }

  .places {
    display: flex;
    gap: calc(var(--u) * 4);
    height: calc(var(--u) * 104);
  }

  .place {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    width: calc(var(--u) * 20);
    color: var(--muted);
    font-size: calc(var(--u) * 16);
    line-height: calc(var(--u) * 20);
    text-align: center;
  }

  .bar {
    height: calc((100% - var(--u) * 20) * var(--tall));
    background: var(--faint);
  }

  .top .bar {
    background: var(--best);
  }

  .table,
  .finishes {
    display: grid;
    align-items: center;
    font-size: calc(var(--u) * 22);
    line-height: 1.1;
  }

  .table {
    grid-template-columns: repeat(3, max-content);
    gap: calc(var(--u) * 9) calc(var(--u) * 20);
  }

  .num {
    text-align: right;
  }

  .label {
    color: var(--muted);
    font-size: calc(var(--u) * 18);
  }

  .finishes {
    grid-template-columns: repeat(2, max-content);
    gap: calc(var(--u) * 11) calc(var(--u) * 14);
    margin-top: calc(var(--u) * 18);
  }

  .team {
    display: flex;
    gap: calc(var(--u) * 7);
  }

  .team .unit {
    width: calc(var(--u) * 40);
    height: calc(var(--u) * 40);
    border-width: calc(var(--u) * 2);
    font-size: calc(var(--u) * 15);
  }

  .grouped {
    outline: calc(var(--u) * 2.5) solid var(--coach);
    outline-offset: calc(var(--u) * 1);
  }
</style>
