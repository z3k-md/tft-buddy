<script setup lang="ts">
  // An image filling its box, or the name's initials when there is no art or it fails to load,
  // so a layout never shifts while icons arrive.
  import { computed, onActivated, ref, watch } from 'vue';

  const props = defineProps<{ src: string | null; label: string }>();
  const failed = ref(false);
  watch(
    () => props.src,
    () => (failed.value = false)
  );
  // Tried again each time a view that's kept while away opens.
  onActivated(() => (failed.value = false));
  const initials = computed(() =>
    (props.label.match(/[A-Za-z0-9]/g) ?? ['?']).slice(0, 2).join('')
  );
</script>

<template>
  <img
    v-if="src && !failed"
    class="art"
    :src="src"
    alt=""
    draggable="false"
    decoding="async"
    @error="failed = true"
  />
  <span v-else class="art initials">{{ initials }}</span>
</template>

<style scoped>
  .art {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    user-select: none;
  }

  .initials {
    display: flex;
    align-items: center;
    justify-content: center;
    background: #1c232d;
    color: var(--muted);
    font-size: 0.75em;
    font-weight: 600;
    letter-spacing: 0.02em;
  }
</style>
