<script setup lang="ts">
  // The overlay over the game: frames around the shop cards of the active plan, and the Collab
  // badge's card while the pointer is over the badge. The window takes no clicks and never takes
  // focus; Rust shows it over the game while TFT is in front and sends `planner://marks` on each
  // change and to refresh marks before they expire.
  import { onMounted, shallowRef } from 'vue';
  import { listen } from '@tauri-apps/api/event';
  import CollabCard from '../collab/CollabCard.vue';
  import { CARD_EVENT, type CollabCard as Card } from '../collab/types';
  import { useSubscriptions } from '../lifecycle';
  import { timePaint, type Timing } from '../perf';
  import ShopMarks from './ShopMarks.vue';
  import { EVENTS, type ShopMarks as Marks } from '../planner/contract/types';

  // Replaced whole with every event: nothing in them needs tracking.
  const marks = shallowRef<Marks | null>(null);
  const card = shallowRef<Card | null>(null);
  const keep = useSubscriptions();

  onMounted(() => {
    void keep(
      listen<Marks & { timing?: Timing }>(EVENTS.marks, ({ payload }) => {
        marks.value = payload;
        timePaint(payload.timing);
      })
    );
    void keep(listen<Card | null>(CARD_EVENT, (e) => (card.value = e.payload)));
  });
</script>

<template>
  <ShopMarks :marks="marks" />
  <CollabCard :card="card" />
</template>
