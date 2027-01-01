<script setup lang="ts">
  // The line into one of Explorer's cards, with what joins it to the one before and whether it's a
  // "not". A click on either turns it over.
  import { tips } from '../tips/tips';

  defineProps<{
    /** None before the first. */
    gate: 'and' | 'or' | null;
    not: boolean;
  }>();
  const emit = defineEmits<{ join: []; flip: [] }>();
</script>

<template>
  <div v-if="gate || not" class="wire" :class="gate">
    <i v-if="gate" />
    <div>
      <button
        v-if="gate"
        class="gate"
        :class="gate"
        v-on="tips.label(gate === 'or' ? 'Either one · Click for and' : 'Both · Click for or')"
        @click="emit('join')"
      >
        {{ gate }}
      </button>
      <i v-if="gate && not" />
      <button
        v-if="not"
        class="gate not"
        v-on="tips.label('Without it · Click for with')"
        @click="emit('flip')"
      >
        not
      </button>
    </div>
    <i />
  </div>
</template>

<style scoped>
  .wire {
    --wire: var(--gold-dark);
    display: flex;
    flex-direction: column;
    align-items: center;
  }
  .wire.or {
    --wire: var(--either);
  }
  .wire > div {
    display: flex;
    align-items: center;
  }
  i {
    width: 2px;
    height: 7px;
    background: var(--wire);
  }
  .wire > div > i {
    width: 7px;
    height: 2px;
  }
  .gate {
    --gate: var(--accent);
    min-width: 44px;
    height: 20px;
    padding: 0 8px;
    border: 1.5px solid var(--gate);
    border-radius: 10px;
    background: var(--deep);
    color: var(--gate);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.06em;
    line-height: 1;
    text-transform: uppercase;
  }
  .gate.or {
    --gate: var(--either);
  }
  .gate.not {
    --gate: var(--bad);
  }
  .gate:hover {
    background: var(--gate);
    color: var(--deep);
  }
</style>
