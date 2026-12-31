<script setup lang="ts">
  // The card in the screen's corner that counts down to an update. Rust shows it and says how long
  // is left (src-tauri/src/windows/update_toast.rs); it closes with the app.
  import { computed, onMounted, shallowRef } from 'vue';
  import { listen } from '@tauri-apps/api/event';
  import BuddyHex from '../button/BuddyHex.vue';
  import { useSubscriptions } from '../lifecycle';

  interface Countdown {
    version: string;
    left_ms: number;
    from_ms: number;
  }

  const countdown = shallowRef<Countdown | null>(null);
  const keep = useSubscriptions();
  onMounted(
    () => void keep(listen<Countdown>('update://countdown', (e) => (countdown.value = e.payload)))
  );

  const seconds = computed(() => Math.ceil((countdown.value?.left_ms ?? 0) / 1000));
  const left = computed(() => {
    const { left_ms, from_ms } = countdown.value ?? { left_ms: 1, from_ms: 1 };
    return `${(left_ms / from_ms) * 100}%`;
  });
</script>

<template>
  <div v-if="countdown" class="card" role="status">
    <BuddyHex class="hex" />
    <div class="text">
      <strong>TFT Buddy {{ countdown.version }}</strong>
      <span>{{ seconds ? `Updating in ${seconds}…` : 'Updating…' }}</span>
    </div>
    <div class="bar"><span :style="{ width: left }" /></div>
  </div>
</template>

<style scoped>
  .card {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100vw;
    height: 100vh;
    padding: 0 16px 3px 14px;
    overflow: hidden;
    border: 1px solid var(--gold-dark);
    border-radius: var(--radius);
    background: linear-gradient(180deg, #19202c, #0d121a 70%);
    color: var(--text);
  }
  .hex {
    flex: none;
    width: 38px;
    height: 38px;
  }
  .text {
    display: grid;
    line-height: 1.35;
  }
  strong {
    font-size: var(--fs-body);
    font-weight: 600;
  }
  .text span {
    color: var(--muted);
    font-size: var(--fs-small);
  }
  .bar {
    position: absolute;
    inset: auto 0 0;
    height: 3px;
    background: var(--accent-dim);
  }
  .bar span {
    display: block;
    height: 100%;
    background: linear-gradient(90deg, var(--gold-dark), var(--gold-bright));
    transition: width 100ms linear;
  }
</style>
