<script setup lang="ts">
  // Whose ranked games are counted, beside what they say: the same choice as in Settings.
  import { computed, ref } from 'vue';
  import type { Sample } from '../contract';
  import Pop from '../ui/Pop.vue';
  import SettingSample from './SettingSample.vue';
  import type { SampleEdit } from './settings';
  import { sampleText } from './settingsText';
  import { tips } from '../planner/tips/tips';

  const props = defineProps<{
    sample: Sample;
    /** Saves a change. Returns why it was refused, or ''. */
    save: (edit: SampleEdit) => Promise<string>;
  }>();
  const label = computed(() => sampleText(props.sample));
  const error = ref('');
</script>

<template>
  <Pop v-on="tips.label('Whose games')">
    <template #label>{{ label }}</template>
    <div class="menu">
      <SettingSample :sample="sample" @change="async (edit) => (error = await save(edit))" />
      <p v-if="error" class="meta error">{{ error }}</p>
    </div>
  </Pop>
</template>

<style scoped src="./setting.css"></style>
<style scoped>
  .menu {
    width: 380px;
    padding: 2px 12px 6px;
    font-size: var(--fs-small);
    --row-height: 40px;
    --item-pad: 0;
    --item-line: 0;
  }
</style>
