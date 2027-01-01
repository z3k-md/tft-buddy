<script setup lang="ts">
  // Whose ranked games the stats count: the lowest rank, of the player or the whole lobby, and a
  // mix of regions.
  import { computed } from 'vue';
  import type { Rank, RankedBy, Region, Sample } from '../contract';
  import { RANKS } from '../planner/sample';
  import SettingChoice from './SettingChoice.vue';
  import type { SampleEdit } from './settings';
  import { REGIONS, toggleRegion } from './settingsText';

  const props = defineProps<{ sample: Sample }>();
  const emit = defineEmits<{ change: [edit: SampleEdit] }>();

  const BY: [RankedBy, string][] = [
    ['player', 'Player'],
    ['lobby', 'Lobby'],
  ];
  /** The one region picked, which stays. */
  const only = (r: Region) => props.sample.regions.length === 1 && props.sample.regions[0] === r;

  /** No lobby can be told to be all Challengers: Rust takes the rank below. */
  const ranks = computed(() =>
    (Object.entries(RANKS) as [Rank, string][]).filter(
      ([rank]) => props.sample.by === 'player' || rank !== 'challenger'
    )
  );
</script>

<template>
  <div class="item rank">
    <div class="row">
      <span id="sample-rank">Rank</span>
      <SettingChoice
        aria-label="Whose rank"
        :options="BY"
        :picked="sample.by"
        @pick="(by) => emit('change', (saved) => ({ ...saved, by }))"
      />
    </div>
    <SettingChoice
      class="ranks"
      aria-labelledby="sample-rank"
      :options="ranks"
      :picked="sample.rank"
      @pick="(rank) => emit('change', (saved) => ({ ...saved, rank }))"
    />
  </div>
  <div class="item">
    <div class="row">
      <span id="sample-regions">Regions</span>
      <div class="segments" role="group" aria-labelledby="sample-regions">
        <button
          v-for="(label, region) in REGIONS"
          :key="region"
          :aria-pressed="sample.regions.includes(region)"
          :aria-disabled="only(region)"
          :class="{ on: sample.regions.includes(region) }"
          @click="only(region) || emit('change', (saved) => toggleRegion(saved, region))"
        >
          {{ label }}
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped src="./setting.css"></style>
<style scoped>
  .item.rank {
    padding: 11px 0 12px;
  }
  .rank .ranks {
    margin-top: 9px;
  }
  .item.rank .ranks :deep(button) {
    flex: 1 1 auto;
    padding: 0 4px;
  }
</style>
