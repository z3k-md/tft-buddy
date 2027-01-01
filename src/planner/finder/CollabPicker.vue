<script setup lang="ts">
  // The set's Collab groups to pick from, those still possible first, filtered by a champion's name.
  import { computed, onMounted, ref } from 'vue';
  import { nameKey, type CatalogIndex } from '../catalog';
  import type { CollabStatus } from '../../contract';
  import { tips } from '../tips/tips';

  const props = defineProps<{
    status: CollabStatus;
    index: CatalogIndex;
  }>();
  const emit = defineEmits<{
    pick: [group: number];
    close: [];
  }>();

  const filter = ref('');
  const input = ref<HTMLInputElement | null>(null);
  onMounted(() => input.value?.focus());

  const rows = computed(() => {
    const typed = nameKey(filter.value);
    const left = new Set(props.status.left);
    const all = props.status.groups.map((units, i) => ({
      i,
      names: units.map((id) => props.index.nameOf(id)),
      left: left.has(i),
    }));
    const shown = all.filter((g) => g.names.some((name) => nameKey(name).startsWith(typed)));
    return [...shown.filter((g) => g.left), ...shown.filter((g) => !g.left)];
  });
</script>

<template>
  <div class="picker">
    <input
      ref="input"
      v-model="filter"
      class="filter"
      type="text"
      spellcheck="false"
      placeholder="Filter by a champion"
      @keydown.esc.stop="emit('close')"
      @keydown.enter="rows.length && emit('pick', rows[0].i)"
    />
    <div class="groups">
      <button
        v-for="g in rows"
        :key="g.i"
        class="group"
        :class="{ out: !g.left, on: status.group === g.i }"
        v-on="tips.label(g.left ? undefined : 'The game has ruled this group out')"
        @click="emit('pick', g.i)"
      >
        <span class="n">{{ g.i + 1 }}</span>
        <span>{{ g.names.join(' · ') }}</span>
      </button>
      <div v-if="!rows.length" class="none">No group has that champion.</div>
    </div>
  </div>
</template>

<style scoped>
  .picker {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 8px;
  }

  .filter {
    height: 26px;
    padding: 0 8px;
    border: 1px solid var(--outline);
    border-radius: 2px;
    background: rgba(0, 0, 0, 0.25);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-small);
  }

  .filter:focus {
    outline: none;
    border-color: var(--accent);
  }

  .groups {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 260px;
    overflow-y: auto;
  }

  .group {
    display: grid;
    grid-template-columns: 20px 1fr;
    align-items: baseline;
    gap: 6px;
    padding: 4px 6px;
    border: 1px solid transparent;
    border-radius: 2px;
    background: transparent;
    color: var(--text);
    font-size: var(--fs-caption);
    text-align: left;
    cursor: pointer;
  }

  .group:hover {
    background: rgba(255, 255, 255, 0.045);
  }

  .group.on {
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }

  .group.out {
    color: var(--faint);
  }

  .group .n {
    color: var(--faint);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .none {
    padding: 6px;
    color: var(--faint);
    font-size: var(--fs-caption);
  }
</style>
