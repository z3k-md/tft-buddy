<script setup lang="ts">
  // Whose ranked games the stats count: the lowest rank, of the player or the whole lobby, and a
  // mix of regions.
  import { computed } from 'vue';
  import type { Rank, RankedBy, Region, Sample } from '../api';
  import { lobbyRank, RANKS } from '../planner/stats';
  import { toggleRegion } from './settingsText';

  const props = defineProps<{ sample: Sample }>();
  const emit = defineEmits<{ set: [sample: Sample] }>();

  const BY: Record<RankedBy, string> = { player: 'Player', lobby: 'Lobby' };
  const REGIONS: Record<Region, string> = { na: 'NA', euw: 'EUW', kr: 'KR' };
  /** The one region picked, which stays. */
  const only = (r: Region) => props.sample.regions.length === 1 && props.sample.regions[0] === r;

  const ranks = computed(() =>
    (Object.keys(RANKS) as Rank[]).filter((r) => props.sample.by === 'player' || lobbyRank(r) === r)
  );

  function pickBy(by: RankedBy) {
    if (by === props.sample.by) return;
    const rank = by === 'lobby' ? lobbyRank(props.sample.rank) : props.sample.rank;
    emit('set', { ...props.sample, by, rank });
  }

  function pickRank(rank: Rank) {
    if (rank !== props.sample.rank) emit('set', { ...props.sample, rank });
  }
</script>

<template>
  <div class="item rank">
    <div class="row">
      <span id="sample-rank">Rank</span>
      <div class="segments" role="radiogroup" aria-label="Whose rank">
        <button
          v-for="(label, by) in BY"
          :key="by"
          role="radio"
          :aria-checked="sample.by === by"
          :class="{ on: sample.by === by }"
          @click="pickBy(by)"
        >
          {{ label }}
        </button>
      </div>
    </div>
    <div class="segments ranks" role="radiogroup" aria-labelledby="sample-rank">
      <button
        v-for="rank in ranks"
        :key="rank"
        role="radio"
        :aria-checked="sample.rank === rank"
        :class="{ on: sample.rank === rank }"
        @click="pickRank(rank)"
      >
        {{ RANKS[rank] }}
      </button>
    </div>
  </div>
  <div class="item row">
    <span id="sample-regions">Regions</span>
    <div class="segments" role="group" aria-labelledby="sample-regions">
      <button
        v-for="(label, region) in REGIONS"
        :key="region"
        :aria-pressed="sample.regions.includes(region)"
        :aria-disabled="only(region)"
        :class="{ on: sample.regions.includes(region) }"
        @click="only(region) || emit('set', toggleRegion(sample, region))"
      >
        {{ label }}
      </button>
    </div>
  </div>
</template>

<style scoped>
  .item.rank {
    padding: 11px 0 12px;
  }
  .rank .ranks {
    margin-top: 9px;
  }
  .item.rank .ranks button {
    flex: 1 1 auto;
    padding: 0 4px;
  }
</style>
