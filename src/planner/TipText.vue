<script setup lang="ts">
  // A run of the game's tooltip text (gamedata.ts `render`): its keyword and stat colours, stat
  // icons as short labels, and line breaks.
  import { STATS, type Span } from './gamedata';

  defineProps<{ spans: Span[] }>();
</script>

<template>
  <span class="tip-text"
    ><template v-for="(s, i) in spans" :key="i"
      ><br v-if="s.kind === 'br'" /><span
        v-else-if="s.kind === 'stat'"
        class="stat-icon"
        :class="`stat-${s.stat}`"
        >{{ STATS[s.stat] }}</span
      ><span v-else :class="s.style ? `t-${s.style}` : undefined">{{ s.text }}</span></template
    ></span
  >
</template>

<style scoped>
  .tip-text {
    white-space: normal;
  }

  .t-keyword {
    color: #f0d08a;
    font-weight: 600;
  }

  .t-bright {
    color: #fff;
    font-weight: 600;
  }

  .t-stat {
    color: #9fd6ff;
  }

  .t-rules,
  .t-reduced {
    color: var(--faint);
  }

  .stat-icon {
    margin: 0 1px 0 2px;
    color: #9fd6ff;
    font-size: 0.82em;
    font-weight: 600;
  }

  .stat-health {
    color: #4ade80;
    font-size: 1em;
  }
</style>
