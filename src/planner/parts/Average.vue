<script setup lang="ts">
  // An average placement, from red to green; a dash on too few boards.
  import { inject, ref } from 'vue';
  import { AVERAGE, grade } from '../grade';
  import { fmtAvg } from '../../ui/numbers';

  defineProps<{ of: number | null }>();
  const average = inject(AVERAGE, ref(null));
</script>

<template>
  <b class="average" :class="of === null ? 'muted' : grade('avg_place', of, average)">{{
    of === null ? '–' : fmtAvg(of)
  }}</b>
</template>

<style scoped>
  .average {
    font-weight: 700;
    line-height: 1;
  }
</style>
