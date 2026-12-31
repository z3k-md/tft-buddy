<script setup lang="ts">
  // Whose ranked games are counted, beside what they say: the same choice as in Settings.
  import { computed } from 'vue';
  import type { Sample } from '../contract';
  import Pop from '../ui/Pop.vue';
  import SettingSample from './SettingSample.vue';
  import { sampleText } from './settingsText';

  const props = defineProps<{ sample: Sample }>();
  const emit = defineEmits<{ set: [sample: Sample] }>();
  const label = computed(() => sampleText(props.sample));
</script>

<template>
  <Pop title="Whose games">
    <template #label>{{ label }}</template>
    <div class="menu">
      <SettingSample :sample="sample" @set="(s) => emit('set', s)" />
    </div>
  </Pop>
</template>

<style scoped>
  .menu {
    width: 380px;
    padding: 2px 12px 6px;
    font-size: var(--fs-small);
  }
  .menu :deep(.row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 40px;
  }
</style>
