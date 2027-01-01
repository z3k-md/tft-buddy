<script lang="ts">
  /** What was typed, and whether Enter ended it or a click away; null for Esc. */
  export type Named = { typed: string; entered: boolean } | null;
</script>

<script setup lang="ts">
  // The field a plan is named in, its text selected as it appears. Enter, Esc or a click away ends
  // it, once.
  import { onBeforeUnmount, onMounted, ref } from 'vue';
  import { MAX_NAME_CHARS } from '../../contract';

  const props = defineProps<{ name: string }>();
  const emit = defineEmits<{ end: [named: Named] }>();

  const draft = ref(props.name);
  const input = ref<HTMLInputElement | null>(null);
  onMounted(() => input.value?.select());

  // The field blurs as it goes, whoever closed it.
  let over = false;
  onBeforeUnmount(() => (over = true));
  function end(named: Named) {
    if (over) return;
    over = true;
    emit('end', named);
  }
</script>

<template>
  <input
    ref="input"
    v-model="draft"
    :maxlength="MAX_NAME_CHARS"
    spellcheck="false"
    @keydown.enter.prevent.stop="end({ typed: draft, entered: true })"
    @keydown.esc.prevent.stop="end(null)"
    @blur="end({ typed: draft, entered: false })"
  />
</template>
