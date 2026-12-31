<script setup lang="ts">
  // Which rows Explorer's open tab lists: champions by star, whose items and of which kind, and the
  // fewest games behind one.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import Face from '../parts/Face.vue';
  import { fmtCount } from '../../ui/numbers';
  import type { Explorer } from './explorer';
  import ExplorerMenu from './ExplorerMenu.vue';
  import { FEWEST, HOLDER_FACES, ITEM_LABELS, type ListedKind } from './rows';

  const props = defineProps<{ index: CatalogIndex; explorer: Explorer }>();
  const { tab, split, holding, held, on, kind, fewest, least } = props.explorer;

  const holders = computed(() => [
    ...held.value.map((id) => ({ value: id, label: props.index.nameOf(id) })),
    { value: null, label: 'Anyone' },
  ]);
  const KINDS = (Object.keys(ITEM_LABELS) as ListedKind[]).map((value) => ({
    value,
    label: ITEM_LABELS[value],
  }));
  const COUNTS = [
    { value: null, label: 'Auto' },
    ...FEWEST.map((value) => ({ value, label: `${fmtCount(value)}+` })),
  ];
</script>

<template>
  <div class="options">
    <button
      v-if="tab === 'champions' && !holding"
      class="pill"
      :aria-pressed="split"
      @click="split = !split"
    >
      By star
    </button>
    <template v-if="tab === 'items'">
      <ExplorerMenu
        v-if="held.length > HOLDER_FACES"
        v-model="on"
        title="Whose items"
        :label="`On ${on ? index.nameOf(on) : 'anyone'}`"
        :choices="holders"
      />
      <span v-else-if="held.length" class="whose">
        <button
          v-for="id in held"
          :key="id"
          class="pill face-pill"
          :aria-pressed="on === id"
          :aria-label="`On ${index.nameOf(id)}`"
          @click="on = id"
        >
          <Face :id="id" :index="index" />
        </button>
        <button class="pill" :aria-pressed="on === null" @click="on = null">Anyone</button>
      </span>
      <ExplorerMenu
        v-model="kind"
        title="Which items"
        :label="kind === 'all' ? 'All items' : ITEM_LABELS[kind]"
        :choices="KINDS"
      />
    </template>
    <ExplorerMenu
      v-model="fewest"
      title="Fewest games a row can have"
      :label="`${fmtCount(least)}+ games`"
      :choices="COUNTS"
    />
  </div>
</template>

<style scoped>
  .options,
  .whose {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .whose {
    margin-right: 6px;
  }
  .face-pill {
    padding: 1px;
  }
  .face-pill[aria-pressed='true'] {
    box-shadow: 0 0 0 1px var(--accent);
  }
  .face-pill .face {
    width: 24px;
    height: 24px;
    border-width: 1px;
  }
</style>
