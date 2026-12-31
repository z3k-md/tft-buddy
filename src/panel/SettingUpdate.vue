<script setup lang="ts">
  // The updates' line in Settings: checks for one now, and installs one that is ready without
  // waiting for the game to end.
  import { ref, watch } from 'vue';
  import { checkForUpdate, installUpdate } from '../api';
  import { errorText } from '../errors';

  /** The version that is downloaded, if any. */
  const props = defineProps<{ ready: string | null }>();

  const busy = ref<'checking' | 'installing' | null>(null);
  /** How the last press went, when there's nothing else to show for it. */
  const outcome = ref('');

  async function press(what: 'checking' | 'installing') {
    busy.value = what;
    outcome.value = '';
    try {
      if (what === 'installing') await installUpdate();
      else if (!(await checkForUpdate())) outcome.value = 'Up to date';
      // The status names it within a second.
      else if (!props.ready)
        await new Promise((named) => watch(() => props.ready, named, { once: true }));
    } catch (e) {
      outcome.value = errorText(e, JSON.stringify);
    }
    busy.value = null;
  }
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
