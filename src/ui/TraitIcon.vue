<script setup lang="ts">
  // A trait's icon, or nothing when it has none. The <img> is the root, so the scoped styles of
  // the component using it reach it as they would an <img> of its own.
  import { computed } from 'vue';
  import { useIcons } from '../art';

  const props = defineProps<{ id: string; icon: string | null }>();
  const icons = useIcons();
  const src = computed(() => icons.trait(props.id, props.icon));
</script>

<template>
  <img v-if="src" :src="src" alt="" draggable="false" />
</template>
