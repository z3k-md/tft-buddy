<script lang="ts">
  import { CatalogIndex } from '../catalog';
  import { createMockBridge } from './mock';

  const mock = createMockBridge();
  const index = new CatalogIndex(await mock.catalog());
</script>

<script setup lang="ts">
  // The planner in a plain browser (`bun run vite`, then http://localhost:1430/), a page for the
  // panel and one for what's drawn over the shop (`?layout=marks`). Dev builds only.
  import { ref } from 'vue';
  import MockPanel from './MockPanel.vue';
  import MockShop from './MockShop.vue';

  const shop = ref(new URLSearchParams(location.search).get('layout') === 'marks');
</script>

<template>
  <div class="harness">
    <nav class="mock-controls">
      <b>TFT Buddy</b>
      <button :class="{ on: !shop }" @click="shop = false">Panel</button>
      <button :class="{ on: shop }" @click="shop = true">Shop marks</button>
    </nav>
    <MockShop v-if="shop" :index="index" />
    <MockPanel v-else :mock="mock" />
  </div>
</template>

<style>
  .harness {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: #07090c;
  }

  .harness nav {
    flex: none;
    height: 40px;
    padding: 0 14px;
  }

  .harness nav b {
    margin-right: 8px;
    color: var(--accent);
  }

  .mock-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    font-size: 12px;
  }

  .mock-controls button {
    height: 24px;
    padding: 0 10px;
    border: 0;
    border-radius: 2px;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
  }

  .mock-controls button.on {
    background: #1e2630;
    color: var(--text);
  }
</style>
