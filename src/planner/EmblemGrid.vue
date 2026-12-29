<script setup lang="ts">
  // The set's emblems, as the game draws them, each by its trait's name. A click adds one to the
  // board (a +1 on its trait, docs/planner.md), a right-click takes one off, and the arrow, or
  // Ctrl and a click, searches for it. Hovering lights the trait's units on the board and shows the
  // emblem's recipe and trait.
  import { computed } from 'vue';
  import type { CatalogIndex, Emblem } from './catalog';
  import { fmtDelta, tone } from './stats';
  import type { TraitTally } from './tally';
  import { useIcons } from '../art';
  import { tips } from './tips';

  const props = defineProps<{
    index: CatalogIndex;
    byTrait: ReadonlyMap<string, TraitTally>;
    /** What each does for what's searched, by item id. */
    known: ReadonlyMap<string, { delta: number | null }>;
    /** There are ranked games to search. */
    searchable: boolean;
  }>();
  const emit = defineEmits<{
    hover: [traitId: string | null];
    adjust: [traitId: string, add: boolean];
    search: [itemId: string];
  }>();

  const icons = useIcons();

  // One Riot has no art for (Hyperpop's) never turns up in a game; "@" still finds it.
  const emblems = computed(() =>
    props.index.emblems
      .filter((e) => e.item.icon)
      .map((e) => ({
        ...e,
        src: icons.emblem(e.item.id, e.item.icon),
        delta: props.known.get(e.item.id)?.delta ?? null,
      }))
  );
  const held = (e: Emblem) => props.byTrait.get(e.trait.id)?.bonus ?? 0;

  function click(e: Emblem, { ctrlKey, metaKey }: MouseEvent) {
    if ((ctrlKey || metaKey) && props.searchable) emit('search', e.item.id);
    else emit('adjust', e.trait.id, true);
  }
</script>

<template>
  <div class="emblems" @pointerleave="emit('hover', null)">
    <div v-for="e in emblems" :key="e.item.id" class="cell">
      <button
        class="tile"
        :class="{ on: held(e) }"
        :aria-label="held(e) + ' held. Add one ' + e.item.name"
        @pointerenter="
          emit('hover', e.trait.id);
          tips.enter(
            { kind: 'trait', id: e.trait.id, emblem: e.item.id },
            $event.currentTarget as Element
          );
        "
        @pointerleave="tips.leave()"
        @click="click(e, $event)"
        @contextmenu.prevent="emit('adjust', e.trait.id, false)"
      >
        <span class="art">
          <img v-if="e.src" :src="e.src" alt="" draggable="false" />
          <span v-if="held(e)" class="copies">×{{ held(e) }}</span>
        </span>
        <span class="name">{{ e.trait.name }}</span>
        <b v-if="e.delta !== null" class="delta" :class="tone(e.delta)">{{ fmtDelta(e.delta) }}</b>
      </button>
      <button
        v-if="searchable"
        class="search"
        title="Search for it"
        :aria-label="`Search for ${e.item.name}`"
        @click="emit('search', e.item.id)"
      >
        <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
          <path
            d="M10.8 6.6a4.2 4.2 0 1 1-8.4 0 4.2 4.2 0 0 1 8.4 0zM9.8 9.8l3.8 3.8"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
          />
        </svg>
      </button>
    </div>
  </div>
</template>

<style scoped>
  .emblems {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 6px;
    padding-top: 8px;
  }

  .cell {
    position: relative;
    display: flex;
    min-width: 0;
  }

  .tile {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    min-width: 0;
    padding: 7px 2px 6px;
    border: 1px solid var(--line);
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.02);
    color: var(--muted);
    cursor: pointer;
    transition:
      background-color 80ms,
      border-color 80ms;
  }

  .tile:hover {
    border-color: var(--gold-line);
    background: var(--hover);
    color: var(--text);
  }

  .tile.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    color: var(--text);
  }

  .art {
    position: relative;
    width: 40px;
    height: 40px;
  }

  .art img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    opacity: 0.7;
    filter: saturate(0.6);
  }

  .tile:hover .art img,
  .tile.on .art img {
    opacity: 1;
    filter: none;
  }

  .copies {
    position: absolute;
    right: -6px;
    bottom: -3px;
    padding: 1px 4px;
    border-radius: 2px;
    background: var(--accent);
    color: #0b0f14;
    font-size: var(--fs-micro);
    font-weight: 800;
  }

  .name {
    max-width: 100%;
    overflow: hidden;
    font-size: var(--fs-caption);
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .delta {
    font-size: 12px;
    line-height: 1;
  }

  /* Comes with the pointer. */
  .search {
    position: absolute;
    top: 3px;
    right: 3px;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 1px solid var(--gold-line);
    border-radius: 2px;
    background: #0b1017;
    color: var(--accent);
    cursor: pointer;
  }

  .cell:not(:hover) .search {
    visibility: hidden;
  }

  .search:hover {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-ink);
  }
</style>
