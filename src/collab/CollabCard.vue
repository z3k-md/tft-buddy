<script setup lang="ts">
  // The Collab badge's card: this match's Collab champions, and how boards placed at each of the
  // trait's breakpoints with them. It opens beside the badge, towards the middle of the game. Mount
  // it in a container that covers the game.
  import { computed } from 'vue';
  import { useIcons } from '../art';
  import Art from '../planner/Art.vue';
  import Average from '../planner/Average.vue';
  import TraitIcon from '../planner/TraitIcon.vue';
  import { costVar } from '../planner/catalog';
  import { fmtCount } from '../planner/stats';
  import type { CollabCard } from './types';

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
      <div v-if="card.badge.steps.length" class="steps">
        <div v-for="s in card.badge.steps" :key="s.at" class="step">
          <span class="at"
            ><TraitIcon :id="card.badge.trait_id" class="icon" :icon="null" />{{ s.at }}</span
          >
          <span class="label">Avg place</span>
          <Average :of="s.average" />
          <span class="boards"
            >{{ fmtCount(s.boards) }} {{ s.boards === 1 ? 'game' : 'games' }}</span
          >
        </div>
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

  .steps {
    display: grid;
    grid-template-columns: repeat(3, max-content) 1fr;
    align-items: center;
    gap: calc(var(--u) * 9) calc(var(--u) * 12);
    margin-top: calc(var(--u) * 14);
    font-size: calc(var(--u) * 24);
    line-height: 1;
  }

  .step {
    display: contents;
  }

  .at {
    display: flex;
    align-items: center;
    gap: calc(var(--u) * 7);
    font-weight: 700;
  }

  .icon {
    width: calc(var(--u) * 26);
    height: calc(var(--u) * 26);
    object-fit: contain;
  }

  .label,
  .boards {
    color: var(--muted);
    font-size: calc(var(--u) * 19);
  }

  .boards {
    text-align: right;
  }
</style>
