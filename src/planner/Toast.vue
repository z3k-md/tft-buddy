<script setup lang="ts">
  // What just happened, in a line at the foot of the planner (notices.ts).
  import type { Note } from './notices';

  defineProps<{ note: Note | null }>();
</script>

<template>
  <Transition name="toast">
    <div v-if="note" :key="note.n" class="toast" :class="note.kind">{{ note.text }}</div>
  </Transition>
</template>

<style scoped>
  .toast {
    position: absolute;
    left: 50%;
    bottom: 14px;
    z-index: 20;
    max-width: 90%;
    padding: 9px 16px;
    border-radius: 2px;
    background: var(--panel-3);
    border: 1px solid rgba(255, 255, 255, 0.1);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.5);
    font-size: var(--fs-small);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transform: translateX(-50%);
    pointer-events: none;
  }

  .toast.ok {
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    color: var(--accent);
  }

  .toast.error {
    border-color: rgba(248, 113, 113, 0.45);
    color: #fca5a5;
  }

  .toast-enter-active,
  .toast-leave-active {
    transition:
      opacity 110ms,
      transform 110ms;
  }

  .toast-enter-from,
  .toast-leave-to {
    opacity: 0;
    transform: translate(-50%, 6px);
  }
</style>
