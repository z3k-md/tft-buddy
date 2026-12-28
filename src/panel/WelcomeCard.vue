<script setup lang="ts">
  // A new install's first look: how to open the planner, and what the shop marks need. Shown until it's read.
  import { computed } from 'vue';
  import { chordLabel } from '../chord';
  import { MAC } from '../platform';

  const props = defineProps<{ hotkey: string }>();
  defineEmits<{ done: [] }>();
  const keys = computed(() => (props.hotkey ? chordLabel(props.hotkey) : ''));
</script>

<template>
  <div class="backdrop">
    <div class="card" role="dialog" aria-label="Welcome to TFT Buddy">
      <h2>Welcome to TFT Buddy</h2>
      <p>
        Click the gold hex<template v-if="keys">
          or press <kbd>{{ keys }}</kbd></template
        >
        to open the planner.
      </p>
      <p v-if="MAC">Allow Screen Recording in System Settings, then reopen TFT Buddy.</p>
      <button class="go" @click="$emit('done')">Start planning</button>
    </div>
  </div>
</template>

<style scoped>
  .backdrop {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(4, 9, 14, 0.72);
    z-index: 30;
  }
  .card {
    width: 520px;
    padding: 26px 30px 28px;
    background: var(--panel);
    border: 1px solid var(--gold-dark);
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.55);
  }
  h2 {
    margin: 0 0 16px;
    color: var(--text);
    font-family: var(--display);
    font-size: 22px;
  }
  p {
    margin: 0 0 10px;
    line-height: 1.45;
  }
  kbd {
    padding: 1px 6px;
    border: 1px solid var(--border);
    border-radius: 2px;
    background: var(--panel-3);
    font: inherit;
  }
  .go {
    margin-top: 12px;
    padding: 9px 18px;
    border: 0;
    border-radius: 2px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: var(--fs-small);
    font-weight: 600;
    cursor: pointer;
  }
  .go:hover {
    background: var(--gold-bright);
  }
</style>
