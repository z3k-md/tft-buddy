<script setup lang="ts">
  // Whose ranked games the stats count: the lowest rank, and a mix of regions.
  import type { Rank, Region, Sample } from '../api';
  import { RANKS } from '../planner/stats';
  import { toggleRegion } from './settingsText';

  const props = defineProps<{ sample: Sample }>();
  const emit = defineEmits<{ set: [sample: Sample] }>();

  const REGIONS: Record<Region, string> = { na: 'NA', euw: 'EUW', kr: 'KR' };
  /** The one region picked, which stays. */
  const only = (r: Region) => props.sample.regions.length === 1 && props.sample.regions[0] === r;

  function pickRank(rank: Rank) {
    if (rank !== props.sample.rank) emit('set', { ...props.sample, rank });
  }
</script>

<template>
  <div class="item rank">
    <span id="sample-rank">Rank</span>
    <div class="segments" role="radiogroup" aria-labelledby="sample-rank">
      <button
        v-for="(label, rank) in RANKS"
        :key="rank"
        role="radio"
        :aria-checked="sample.rank === rank"
        :class="{ on: sample.rank === rank }"
        @click="pickRank(rank)"
      >
        {{ label }}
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
  .rank .segments {
    margin-top: 9px;
  }
  .item.rank .segments button {
    flex: 1 1 auto;
    padding: 0 4px;
  }
</style>
