<script setup lang="ts">
  // Explorer's left column: everything the player can say they have, in tabs, or what the search
  // finds. A click holds one, a right-click lets one go.
  import { computed, nextTick, ref, watch } from 'vue';
  import { byCostThenName, type CatalogIndex } from './catalog';
  import { canHold, countOf, craftable } from './explorer';
  import Face from './Face.vue';
  import { HoldSearch } from './holdSearch';
  import { byComponents, inComponentOrder } from './items';

  const props = defineProps<{ index: CatalogIndex; held: readonly string[]; query: string }>();
  const emit = defineEmits<{ hold: [id: string]; release: [id: string] }>();

  const TABS = ['Items', 'Emblems', 'Champions'] as const;
  const tab = ref<(typeof TABS)[number]>('Items');

  const groups = computed(() => {
    const { catalog, emblems, units } = props.index;
    const ids = (of: readonly { id: string }[]) => of.map((x) => x.id);
    if (tab.value === 'Emblems')
      return [{ label: '', wide: false, ids: ids(emblems.map((e) => e.item)) }];
    if (tab.value === 'Champions')
      return [{ label: '', wide: false, ids: ids([...units].sort(byCostThenName)) }];
    const made = catalog.items.filter((i) => i.kind === 'completed' && i.components);
    return [
      { label: 'Components', wide: true, ids: ids(inComponentOrder(catalog.items)) },
      { label: 'Completed', wide: false, ids: ids(byComponents(made)) },
    ];
  });

  const counts = computed(() => countOf(props.held));
  /** Items the loose components can make. */
  const ready = computed(() => {
    const loose = props.held.filter((id) => props.index.item(id)?.kind === 'component');
    return new Set(props.index.catalog.items.filter((i) => craftable(i, loose)).map((i) => i.id));
  });
  function name(id: string) {
    const item = props.index.item(id);
    const trait = item?.grants_trait ? props.index.trait(item.grants_trait) : null;
    return trait?.name ?? item?.name ?? props.index.unit(id)?.name ?? id;
  }

  const search = computed(() => new HoldSearch(props.index));
  const found = computed(() => search.value.search(props.query));
  const cursor = ref(0);
  const root = ref<HTMLElement | null>(null);
  watch(found, () => (cursor.value = 0));
  function kind(id: string) {
    const kind = props.index.item(id)?.kind ?? 'champion';
    return kind[0].toUpperCase() + kind.slice(1);
  }

  function hold(id: string | undefined) {
    if (id && canHold(props.index, props.held, id)) emit('hold', id);
  }
  defineExpose({
    move(step: number) {
      cursor.value = Math.max(0, Math.min(found.value.length - 1, cursor.value + step));
      void nextTick(() =>
        root.value?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest' })
      );
    },
    commit: () => hold(found.value[cursor.value]),
    switchTab: () => (tab.value = TABS[(TABS.indexOf(tab.value) + 1) % TABS.length]),
  });
</script>

<template>
  <section ref="root" class="picker" aria-label="What you have">
    <div v-if="query.trim()" class="found">
      <button
        v-for="(id, i) in found"
        :key="id"
        class="hit"
        :aria-current="cursor === i"
        :disabled="!canHold(index, held, id)"
        @pointermove="cursor = i"
        @click="hold(id)"
        @contextmenu.prevent="emit('release', id)"
      >
        <Face :index="index" :id="id" />
        <span class="name">{{ index.unit(id)?.name ?? index.item(id)?.name }}</span>
        <span class="kind">{{ kind(id) }}</span>
      </button>
      <p v-if="!found.length" class="none">No matches</p>
    </div>
    <template v-else>
      <div class="tabs" role="tablist">
        <button v-for="t in TABS" :key="t" role="tab" :aria-selected="tab === t" @click="tab = t">
          {{ t }}
        </button>
      </div>
      <div :key="tab" class="body">
        <template v-for="g in groups" :key="g.label">
          <h3 v-if="g.label">{{ g.label }}</h3>
          <div class="grid" :class="{ wide: g.wide, named: tab === 'Emblems' }">
            <button
              v-for="id in g.ids"
              :key="id"
              class="tile"
              :class="{ held: counts.has(id), ready: ready.has(id) }"
              :aria-label="`Hold ${name(id)}`"
              @click="hold(id)"
              @contextmenu.prevent="emit('release', id)"
            >
              <Face :index="index" :id="id" />
              <span v-if="(counts.get(id) ?? 0) > 1" class="count">{{ counts.get(id) }}</span>
              <span v-if="tab === 'Emblems'" class="name">{{ name(id) }}</span>
            </button>
          </div>
        </template>
      </div>
    </template>
  </section>
</template>

<style scoped>
  .picker {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 9px 7px;
    background: rgba(5, 9, 14, 0.45);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .tabs {
    display: flex;
    margin-bottom: 9px;
  }
  .tabs button {
    flex: 1;
    height: 30px;
    padding: 0;
    margin-left: -1px;
    font-weight: 600;
    background: transparent;
    border-color: var(--line);
    color: var(--muted);
  }
  .tabs button[aria-selected='true'],
  .tabs button:hover {
    position: relative;
    background: var(--accent-dim);
    border-color: var(--accent);
    color: var(--text);
  }
  .body,
  .found {
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
  }
  h3 {
    margin: 0 3px 6px;
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 400;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 7px 6px;
    padding: 2px 3px 10px;
  }
  .grid.wide {
    grid-template-columns: repeat(10, 1fr);
    gap: 3px;
  }
  .grid.named {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
  .tile {
    position: relative;
    display: grid;
    justify-items: center;
    gap: 3px;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
  }
  .tile .face {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
  }
  .named .face {
    width: 42px;
  }
  .tile:hover .face {
    filter: brightness(1.2);
  }
  .tile.ready .face {
    border-color: var(--have);
  }
  .tile.held {
    color: var(--text);
  }
  .tile.held .face {
    border-color: var(--gold-bright);
    box-shadow: 0 0 0 1px var(--gold-bright);
  }
  .tile .name {
    max-width: 100%;
    font-size: var(--fs-caption);
  }
  .count {
    position: absolute;
    top: -4px;
    right: -4px;
    min-width: 16px;
    border-radius: 8px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 11px;
    font-weight: 700;
    line-height: 16px;
  }
  .named .count {
    right: 8px;
  }
  .hit {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 5px 7px;
    border-color: transparent;
    background: none;
    text-align: left;
  }
  .hit[aria-current='true'] {
    background: var(--accent-dim);
    border-color: var(--gold-line);
  }
  .name {
    overflow: hidden;
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .kind {
    margin-left: auto;
  }
  .kind,
  .none {
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .none {
    margin: 6px;
  }
</style>
