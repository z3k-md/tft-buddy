<script setup lang="ts">
  // PlannerView as the panel drawn over a stand-in game. close() hides it and Ctrl+H shows it, as
  // the shell does: it lives on while hidden.
  import { onBeforeUnmount, onMounted, ref } from 'vue';
  import type { Sample } from '../../contract';
  import { createMarksSwitch } from '../../marks';
  import { fitPage } from '../../panel/fit';
  import SampleMenu from '../../panel/SampleMenu.vue';
  import type { PlannerBridge } from '../bridge';
  import PlannerView from '../PlannerView.vue';
  import { useStats } from '../stats';

  const props = defineProps<{ mock: PlannerBridge }>();

  const open = ref(true);
  const opened = new Set<() => void>();
  const bridge: PlannerBridge = {
    ...props.mock,
    close: async () => {
      open.value = false;
    },
    onOpened: async (cb) => {
      opened.add(cb);
      return () => opened.delete(cb);
    },
  };
  const stats = useStats(bridge);
  const sample = ref<Sample>({ by: 'player', rank: 'emerald', regions: ['na', 'euw', 'kr'] });
  const highlights = createMarksSwitch(async (on) => on);
  const highlighting = highlights.on;
  function onKey(e: KeyboardEvent) {
    if (e.ctrlKey && !e.shiftKey && !e.altKey && e.code === 'KeyH') {
      e.preventDefault();
      open.value = !open.value;
      if (open.value) requestAnimationFrame(() => opened.forEach((cb) => cb()));
    }
  }
  onMounted(() => window.addEventListener('keydown', onKey));
  onBeforeUnmount(() => window.removeEventListener('keydown', onKey));
</script>

<template>
  <div class="game">
    <div class="mock-controls">
      <button :class="{ on: highlighting }" @click="highlights.set(!highlighting)">
        Highlights
      </button>
      <span class="muted">Esc closes · Ctrl+H reopens · paste a team code to import</span>
    </div>
    <div class="game-hud">
      <div v-for="n in 5" :key="n" class="fake-card" aria-hidden="true" />
    </div>
    <div v-show="open" :style="fitPage(1240, 800)">
      <PlannerView :bridge="bridge" :stats="stats" :paused="!open" :highlights="highlights">
        <template #sample
          ><SampleMenu :sample="sample" :save="async (edit) => ((sample = edit(sample)), '')"
        /></template>
      </PlannerView>
    </div>
  </div>
</template>

<style scoped>
  .game {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    background:
      radial-gradient(ellipse at 30% 20%, rgba(80, 120, 170, 0.35), transparent 60%),
      radial-gradient(ellipse at 75% 70%, rgba(150, 90, 60, 0.3), transparent 55%),
      linear-gradient(160deg, #1d2a3a, #2b2620 60%, #191a1d);
  }

  .mock-controls {
    position: absolute;
    top: 8px;
    left: 8px;
  }

  .game-hud {
    position: absolute;
    left: 50%;
    bottom: 12px;
    transform: translateX(-50%);
    display: flex;
    gap: 8px;
  }

  .fake-card {
    width: 110px;
    height: 80px;
    border-radius: 2px;
    background: linear-gradient(180deg, #3b4a5c, #1b222b);
    opacity: 0.6;
  }
</style>
