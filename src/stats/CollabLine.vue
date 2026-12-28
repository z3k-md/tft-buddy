<script setup lang="ts">
  // The stats window's Collab line (./collab.ts): the bar starts empty with all 40 groups
  // possible, fills as the shop rules groups out, and is full only once the group is known, when
  // its champions replace the count. Shop reads that disagree are named in red.
  import type { CollabView } from './collab';

  defineProps<{ view: CollabView }>();
</script>

<template>
  <div class="collab" :class="{ known: view.kind === 'known' }">
    <span class="label">Collab</span>
    <span class="bar"
      ><span :style="{ width: `${view.kind === 'none' ? 0 : view.progress * 100}%` }"
    /></span>
    <span v-if="view.kind === 'none'" class="dim">waiting for the shop</span>
    <span v-else-if="view.kind === 'open'" class="text"
      ><b>{{ view.left }}</b> of {{ view.total }} possible</span
    >
    <span v-else class="text">
      <span class="check">✓</span> {{ view.units.join(' · ') }}
      <span v-if="view.picked" class="dim">(picked)</span>
      <span v-else-if="view.at" class="dim">at {{ view.at }}</span>
    </span>
    <span v-if="view.kind !== 'none' && view.disagree" class="against">✗ {{ view.disagree }}</span>
  </div>
</template>

<style scoped>
  .collab {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 5px 0 6px;
    border-top: 1px solid var(--gold-line);
    white-space: nowrap;
  }

  .label {
    flex: none;
    color: var(--muted);
  }

  .bar {
    flex: none;
    width: 90px;
    height: 6px;
    border-radius: 3px;
    background: rgba(255, 255, 255, 0.1);
    overflow: hidden;
  }

  .bar span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--muted);
    transition: width 0.3s ease;
  }

  .known .bar span {
    background: var(--gold-bright);
  }

  .text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--muted);
  }

  .text b {
    color: var(--text);
    font-weight: 600;
  }

  .known .text {
    color: var(--gold-bright);
  }

  .check {
    font-weight: 700;
  }

  .dim {
    color: var(--faint);
  }

  .against {
    flex: none;
    margin-left: auto;
    color: var(--low);
    font-size: var(--fs-micro);
  }
</style>
