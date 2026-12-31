<script setup lang="ts">
  // What something changes: its average less another one, both as shown.
  import { computed } from 'vue';
  import { fmtDelta, tone } from '../stats';
  import { less } from '../terms';

  const props = defineProps<{ of: number | null; than: number | null }>();
  const by = computed(() => less(props.of, props.than));
</script>

<template>
  <b class="delta" :class="by === null ? 'muted' : tone(by)">{{
    by === null ? '–' : fmtDelta(by)
  }}</b>
</template>

<style scoped>
  .delta {
    font-weight: 650;
    white-space: nowrap;
  }
</style>
