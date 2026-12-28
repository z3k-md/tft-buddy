<script setup lang="ts">
  // The overlay over the game: frames around the shop cards of the followed plan. The window takes
  // no clicks and never takes focus; Rust shows it over the game while TFT is in front and sends
  // `planner://marks` on each change and to refresh marks before they expire.
  import { onMounted, shallowRef } from 'vue';
  import { listen } from '@tauri-apps/api/event';
  import { useSubscriptions } from '../lifecycle';
  import ShopMarks from './ShopMarks.vue';
  import { EVENTS, type ShopMarks as Marks } from '../planner/types';

  // Replaced whole with every event: nothing in it needs tracking.
  const marks = shallowRef<Marks | null>(null);
  const keep = useSubscriptions();

  onMounted(() => void keep(listen<Marks>(EVENTS.marks, (e) => (marks.value = e.payload))));
</script>

<template>
  <ShopMarks :marks="marks" />
</template>
