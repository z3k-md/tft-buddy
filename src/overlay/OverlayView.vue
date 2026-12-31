<script setup lang="ts">
  // The overlay over the game: frames around the shop cards of the active plan, and the Collab
  // badge's card while the pointer is over the badge. The window takes no clicks and never takes
  // focus; Rust shows it over the game while TFT is in front and sends `planner://marks` on each
  // change and to refresh marks before they expire.
  import { onMounted, shallowRef } from 'vue';
  import { listen } from '../ipc';
  import CollabCard from '../collab/CollabCard.vue';
  import type { CollabCard as Card, SentMarks as Marks } from '../contract';
  import { useSubscriptions } from '../lifecycle';
  import { timePaint } from '../perf';
  import ShopMarks from './ShopMarks.vue';

  // Replaced whole with every event: nothing in them needs tracking.
  const marks = shallowRef<Marks | null>(null);
  const card = shallowRef<Card | null>(null);
  const keep = useSubscriptions();

  onMounted(() => {
    void keep(
      listen('planner://marks', (sent) => {
        marks.value = sent;
        timePaint(sent.timing);
      })
    );
    void keep(listen('collab://card', (c) => (card.value = c)));
  });
</script>

<template>
  <ShopMarks :marks="marks" />
  <CollabCard :card="card" />
</template>
