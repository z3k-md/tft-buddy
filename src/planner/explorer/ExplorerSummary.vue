<script setup lang="ts">
  // How the games Explorer's filters leave went, over the table, with whose games they are beside it.
  import type { Finishes } from '../../contract';
  import { tips } from '../tips/tips';
  import Average from '../parts/Average.vue';
  import { fmtCount, fmtShare } from '../../ui/numbers';
  import { ADJUSTED } from './rows';

  defineProps<{ total: Finishes | null; busy: boolean }>();
</script>

<template>
  <div class="sum" :aria-busy="busy">
    <template v-if="total">
      <div class="big">
        <small>Actual avg</small>
        <Average :of="total.average" />
      </div>
      <div>
        <small>Top 4</small><b>{{ total.boards ? fmtShare(total.top4) : '–' }}</b>
      </div>
      <div>
        <small>Win</small><b>{{ total.boards ? fmtShare(total.win) : '–' }}</b>
      </div>
      <div>
        <small>Games</small><b>{{ fmtCount(total.boards) }}</b>
      </div>
      <div class="adjusted" v-on="tips.label(ADJUSTED)">
        <small>Adjusted avg</small>
        <div><Average :of="total.adjusted" /> <small>vs similar boards</small></div>
      </div>
    </template>
    <div class="sample"><slot /></div>
  </div>
</template>

<style scoped>
  .sum {
    flex: none;
    display: flex;
    align-items: center;
    gap: 22px;
    height: 66px;
  }
  /* Only an answer that takes a while dims the last one. */
  .sum[aria-busy='true'] > :not(.sample) {
    opacity: 0.5;
    transition: opacity 0s 0.25s;
  }
  small {
    display: block;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .sum b {
    display: block;
    font-size: 19px;
    line-height: 26px;
  }
  .sum .big b {
    font-size: 26px;
  }
  .adjusted {
    padding-left: 22px;
    border-left: 1px solid var(--gold-line);
  }
  .adjusted div {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .sample {
    margin-left: auto;
  }
</style>
