<script setup lang="ts">
  // An average placement, from red to green; a dash on too few boards.
  import { fmtAvg, grade } from './stats';

  defineProps<{ of: number | null }>();
</script>

<template>
  <b class="average" :class="of === null ? 'muted' : grade('avg_place', of)">{{
    of === null ? '–' : fmtAvg(of)
  }}</b>
</template>

<style scoped>
  .average {
    font-weight: 700;
    line-height: 1;
  }
</style>
