<script setup lang="ts">
  // What something changes: its average less another one, both as shown.
  import { computed } from 'vue';
  import { fmtDelta, less } from '../../ui/numbers';
  import { tone } from '../../ui/colours';

  const props = defineProps<{ of: number | null; than: number | null }>();
  const by = computed(() => less(props.of, props.than));
</script>

<template>
  <b class="delta" :class="by === null ? 'muted' : tone(by)">{{ fmtDelta(by) }}</b>
</template>

<style scoped>
  .delta {
    font-weight: 650;
    white-space: nowrap;
  }
</style>
