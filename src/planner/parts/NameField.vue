<script setup lang="ts">
  // The field a plan is named in, its text selected as it appears. Enter, Esc or a click away ends
  // it, once.
  import { onBeforeUnmount, onMounted, ref } from 'vue';
  import { MAX_NAME_CHARS } from '../contract/types';

  const props = defineProps<{ name: string }>();
  const emit = defineEmits<{
    /** What was typed, null on Esc; `entered` tells Enter from a click away. */
    end: [typed: string | null, entered: boolean];
  }>();

  const draft = ref(props.name);
  const input = ref<HTMLInputElement | null>(null);
  onMounted(() => input.value?.select());

  // The field blurs as it goes, whoever closed it.
  let over = false;
  onBeforeUnmount(() => (over = true));
  function end(typed: string | null, entered = false) {
    if (over) return;
    over = true;
    emit('end', typed, entered);
  }
</script>

<template>
  <input
    ref="input"
    v-model="draft"
    :maxlength="MAX_NAME_CHARS"
    spellcheck="false"
    @keydown.enter.prevent.stop="end(draft, true)"
    @keydown.esc.prevent.stop="end(null)"
    @blur="end(draft)"
  />
</template>
