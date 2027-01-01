<script setup lang="ts" generic="T extends string | number | null">
  // One of a few, picked from a list under a small control that says which.
  import Pop from '../../ui/Pop.vue';
  import { tips } from '../tips/tips';

  defineProps<{
    title: string;
    label: string;
    choices: readonly { value: T; label: string }[];
  }>();
  const picked = defineModel<T>({ required: true });
</script>

<template>
  <Pop v-on="tips.label(title)">
    <template #label>{{ label }}</template>
    <template #default="{ close }">
      <div class="choices">
        <button
          v-for="c in choices"
          :key="c.label"
          class="choice"
          :aria-pressed="picked === c.value"
          @click="((picked = c.value), close())"
        >
          {{ c.label }}
        </button>
      </div>
    </template>
  </Pop>
</template>

<style scoped>
  .choices {
    max-height: 420px;
    overflow-y: auto;
  }
  .choice {
    display: block;
    width: 100%;
    min-width: 110px;
    padding: 6px 10px;
    border: 0;
    background: none;
    font-size: var(--fs-small);
    text-align: left;
    white-space: nowrap;
  }
  .choice:hover {
    background: var(--hover);
  }
  .choice[aria-pressed='true'] {
    color: var(--gold-bright);
  }
</style>
