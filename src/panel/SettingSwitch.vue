<script setup lang="ts">
  // One on/off line in Settings: its label and a switch. The whole line flips it.
  defineProps<{ label: string; on: boolean }>();
  defineEmits<{ set: [on: boolean] }>();
</script>

<template>
  <div class="item">
    <button class="switch-row row" role="switch" :aria-checked="on" @click="$emit('set', !on)">
      <span>{{ label }}</span>
      <span class="track" :class="{ on }" aria-hidden="true"><span class="knob" /></span>
    </button>
  </div>
</template>

<style scoped src="./setting.css"></style>
<style scoped>
  .switch-row {
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    text-align: left;
  }
  .track {
    flex: none;
    display: flex;
    align-items: center;
    width: 44px;
    height: 24px;
    padding: 0 2.5px;
    border: 1.5px solid var(--gold-dark);
    border-radius: 12px;
    background: #0e151c;
    transition: background 120ms;
  }
  .knob {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--muted);
    transition: transform 120ms ease;
  }
  .switch-row:hover .track {
    border-color: var(--accent);
  }
  /* On: the header switch's teal. The knob travels the track's 36px of room less its own 16. */
  .track.on {
    border-color: var(--accent);
    background: #0596aa;
  }
  .track.on .knob {
    transform: translateX(20px);
    background: var(--text);
  }
  .switch-row:hover .track.on {
    border-color: var(--gold-bright);
  }
</style>
