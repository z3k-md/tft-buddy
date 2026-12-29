<script setup lang="ts">
  // The glyphs on the panel's buttons, solid like the game's own, on one 24-unit grid in the
  // current colour. The button sizes them.
  defineProps<{
    name:
      | 'snapshot'
      | 'undo'
      | 'clear'
      | 'copy'
      | 'duplicate'
      | 'star'
      | 'comps'
      | 'explorer'
      | 'board'
      | 'back'
      | 'settings'
      | 'close';
  }>();
</script>

<template>
  <svg class="solid" viewBox="0 0 24 24" aria-hidden="true">
    <!-- A camera. -->
    <path
      v-if="name === 'snapshot'"
      fill-rule="evenodd"
      d="M8.8 4h6.4l1.6 2.6h3A1.8 1.8 0 0 1 21.6 8.4v9.8a1.8 1.8 0 0 1-1.8 1.8H4.2a1.8 1.8 0 0 1-1.8-1.8V8.4a1.8 1.8 0 0 1 1.8-1.8h3zM12 8.8a4.2 4.2 0 1 0 0 8.4 4.2 4.2 0 0 0 0-8.4zM12 11a2 2 0 1 0 0 4 2 2 0 0 0 0-4z"
    />
    <!-- An arrow hooking back on itself. -->
    <template v-else-if="name === 'undo'">
      <path d="M10 2.8v11L2.6 8.3z" />
      <path class="line" d="M9 8.3h6.2a5.1 5.1 0 0 1 0 10.2H9.5" />
    </template>
    <!-- A broom, sweeping up dust. -->
    <template v-else-if="name === 'clear'">
      <path class="line" d="M20.7 3.3 15 9" />
      <path class="line thin" d="m11.2 8.8 4 4" />
      <path
        d="M9.4 10.6l4 4c0 3-1.4 5.6-4 7.4l-.8-2.8-1.7 1.4-.3-3.2-3.2-.3 1.4-1.7L2 14.6c1.8-2.6 4.4-4 7.4-4z"
      />
      <circle cx="4" cy="8.2" r="1.3" />
      <circle cx="7.6" cy="4.6" r="1.6" />
    </template>
    <template v-else-if="name === 'copy'">
      <rect x="9" y="8.5" width="12" height="13" rx="1.8" />
      <path
        class="line thin"
        d="M5.8 16H5a1.4 1.4 0 0 1-1.4-1.4V4.4A1.4 1.4 0 0 1 5 3h8.6A1.4 1.4 0 0 1 15 4.4v.8"
      />
    </template>
    <!-- A hex behind another. -->
    <template v-else-if="name === 'duplicate'">
      <path d="M9 9l6.5 3.75v7.5L9 24l-6.5-3.75v-7.5z" />
      <path class="line thin" d="M8.6 5.2 14.8 1.6l6.2 3.6v7.2l-1.8 1" />
    </template>
    <path
      v-else-if="name === 'star'"
      d="M12 2.6l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.4l-5.8 3.1 1.1-6.5L2.6 9.4l6.5-.9z"
    />
    <path
      v-else-if="name === 'comps'"
      d="M2.5 4h4.6v16H2.5zM8.7 4h4.6v16H8.7zM14.6 5.3l4.3-1.1 3.6 15-4.3 1.1z"
    />
    <path
      v-else-if="name === 'explorer'"
      d="M3 11h4.4v6.6H3zM9.8 4h4.4v13.6H9.8zM16.6 8H21v9.6h-4.4zM2.6 19.2h18.8V21H2.6z"
    />
    <!-- A hex of the board, with a plus cut out of it. -->
    <path
      v-else-if="name === 'board'"
      fill-rule="evenodd"
      d="M12 1.8l8.8 5.1v10.2L12 22.2l-8.8-5.1V6.9zM10.7 7.4v3.3H7.4v2.6h3.3v3.3h2.6v-3.3h3.3v-2.6h-3.3V7.4z"
    />
    <template v-else-if="name === 'back'">
      <path d="M11 4.5v15L2.6 12z" />
      <path class="line" d="M10 12h10.5" />
    </template>
    <path
      v-else-if="name === 'settings'"
      fill-rule="evenodd"
      d="M10 4.7L10.2 1.7L13.8 1.7L14 4.7L15.7 5.4L18 3.5L20.5 6L18.6 8.3L19.3 10L22.3 10.2L22.3 13.8L19.3 14L18.6 15.7L20.5 18L18 20.5L15.7 18.6L14 19.3L13.8 22.3L10.2 22.3L10 19.3L8.3 18.6L6 20.5L3.5 18L5.4 15.7L4.7 14L1.7 13.8L1.7 10.2L4.7 10L5.4 8.3L3.5 6L6 3.5L8.3 5.4zM12 8.6a3.4 3.4 0 1 0 0 6.8 3.4 3.4 0 0 0 0-6.8z"
    />
    <path v-else class="line close" d="m5.5 5.5 13 13M18.5 5.5l-13 13" />
  </svg>
</template>

<style scoped>
  .solid {
    flex: none;
    fill: currentColor;
  }

  .line {
    fill: none;
    stroke: currentColor;
    stroke-width: 2.7;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .line.thin {
    stroke-width: 2.2;
  }

  .line.close {
    stroke-width: 3;
  }
</style>
