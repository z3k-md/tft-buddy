<script setup lang="ts">
  // The updates' line in Settings: checks for one now, and installs one that is ready without
  // waiting for the game to end.
  import { invoke } from '../ipc';
  import { useUpdate } from './useUpdate';

  /** The version that is downloaded, if any. */
  const props = defineProps<{ ready: string | null }>();

  const { busy, outcome, press } = useUpdate(() => props.ready, {
    check: () => invoke('update_check'),
    install: () => invoke('update_install'),
  });
</script>

<template>
  <div class="update item">
    <span>{{ ready ? `Version ${ready}` : 'Updates' }}</span>
    <span class="outcome" role="status">{{
      outcome || (ready ? 'Installs after your game' : '')
    }}</span>
    <button
      v-if="busy === 'installing' || (ready && !busy)"
      :disabled="!!busy"
      @click="press('installing')"
    >
      {{ busy ? 'Installing…' : 'Install now' }}
    </button>
    <button v-else :disabled="!!busy" @click="press('checking')">
      {{ busy ? 'Checking…' : 'Check for updates' }}
    </button>
  </div>
</template>

<style scoped>
  .update {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 44px;
  }
  .outcome {
    margin-left: auto;
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  button {
    height: 32px;
  }
</style>
