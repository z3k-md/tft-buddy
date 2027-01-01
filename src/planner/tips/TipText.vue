<script setup lang="ts">
  // A run of the game's tooltip text (template.ts `render`): its keyword and stat colours, stat
  // icons, and line breaks.
  import type { Span } from '../gametext/template';
  import StatIcon from './StatIcon.vue';

  defineProps<{ spans: Span[] }>();
</script>

<template>
  <span class="tip-text"
    ><template v-for="(s, i) in spans" :key="i"
      ><br v-if="s.kind === 'br'" /><StatIcon
        v-else-if="s.kind === 'stat'"
        class="stat"
        :stat="s.stat"
      /><span v-else :class="s.style ? `t-${s.style}` : undefined">{{ s.text }}</span></template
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

  .stat {
    margin: 0 1px 0 2px;
  }
</style>
