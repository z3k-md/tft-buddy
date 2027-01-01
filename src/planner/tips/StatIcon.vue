<script setup lang="ts">
  // One of the game's stat icons (template.ts `STATS`), sized by the text it's in; its label for
  // one without art.
  import { STATS } from '../gametext/template';

  defineProps<{ stat: string }>();

  const FILES = import.meta.glob<string>('../../art/stats/*.png', {
    eager: true,
    import: 'default',
  });
  const srcOf = (stat: string): string | undefined => FILES[`../../art/stats/${stat}.png`];
</script>

<template>
  <img
    v-if="srcOf(stat)"
    class="stat-icon"
    :src="srcOf(stat)"
    :alt="STATS[stat]"
    draggable="false"
  />
  <span v-else class="stat-icon">{{ STATS[stat] }}</span>
</template>

<style scoped>
  .stat-icon {
    color: #9fd6ff;
    font-size: 0.82em;
    font-weight: 600;
  }

  img.stat-icon {
    flex: none;
    width: 14px;
    height: 14px;
    vertical-align: -2px;
  }
</style>
