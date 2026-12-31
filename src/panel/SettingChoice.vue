<script setup lang="ts" generic="T extends string">
  // One of a few, side by side, in Settings.
  defineProps<{ options: (readonly [value: T, label: string])[]; picked: T }>();
  /** Another than the one picked. */
  defineEmits<{ pick: [value: T] }>();
</script>

<template>
  <div class="segments" role="radiogroup">
    <button
      v-for="[value, label] in options"
      :key="value"
      role="radio"
      :aria-checked="value === picked"
      :class="{ on: value === picked }"
      @click="value === picked || $emit('pick', value)"
    >
      {{ label }}
    </button>
  </div>
</template>
