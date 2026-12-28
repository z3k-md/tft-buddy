<script setup lang="ts">
  // The set's emblems, as the game draws them: origins then classes (one grid when the catalog
  // doesn't tell them apart), each by its trait's name. An emblem the player holds is a +1 on
  // its trait (docs/planner.md): each click adds another copy.
  // Hovering lights the trait's units on the board and shows the emblem's recipe and trait. With
  // stats (a stats server set), each emblem they cover gets a corner arrow to its own page.
  import { computed } from 'vue';
  import { TRAIT_KINDS, type CatalogIndex, type Emblem } from './catalog';
  import type { TraitTally } from './tally';
  import { useIcons } from '../art';
  import { tips } from './tips';

  const props = defineProps<{
    index: CatalogIndex;
    byTrait: ReadonlyMap<string, TraitTally>;
    /** Emblem item ids with stats to open. */
    withStats?: ReadonlySet<string>;
  }>();
  const emit = defineEmits<{
    hover: [traitId: string | null];
    adjust: [traitId: string, add: boolean];
    /** Open the emblem's stats. */
    stats: [itemId: string];
  }>();

  const icons = useIcons();

  const groups = computed(() => {
    // One Riot has no art for (Hyperpop's) all but never turns up in a game; "@" still finds it.
    const all = props.index.emblems.filter((e) => e.item.icon);
    if (!props.index.hasKinds) return [{ key: 'all', label: '', emblems: all }];
    return TRAIT_KINDS.map(([kind, label]) => ({
      key: kind,
      label,
      emblems: all.filter((e) => e.trait.kind === kind),
    })).filter((g) => g.emblems.length);
  });

  const held = (e: Emblem) => props.byTrait.get(e.trait.id)?.bonus ?? 0;
</script>

<template>
  <div class="emblems" @pointerleave="emit('hover', null)">
    <p class="lead">Click to add one emblem · Right-click to remove one</p>
    <template v-for="g in groups" :key="g.key">
      <div v-if="g.label" class="group-head">{{ g.label }}</div>
      <div class="grid">
        <div v-for="e in g.emblems" :key="e.item.id" class="cell">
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
            @click="emit('adjust', e.trait.id, true)"
            @contextmenu.prevent="emit('adjust', e.trait.id, false)"
          >
            <span class="art">
              <img
                v-if="icons.emblem(e.item.id, e.item.icon)"
                :src="icons.emblem(e.item.id, e.item.icon)!"
                alt=""
                draggable="false"
              />
              <span v-if="held(e)" class="copies">×{{ held(e) }}</span>
            </span>
            <span class="name">{{ e.trait.name }}</span>
          </button>
          <button
            v-if="withStats?.has(e.item.id)"
            class="stats"
            :title="`Best comps and holders for ${e.item.name}`"
            :aria-label="`${e.item.name} stats`"
            @click="emit('stats', e.item.id)"
          >
            <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
              <path
                d="M3 8h9.5M8.5 3.5 13 8l-4.5 4.5"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
        </div>
      </div>
    </template>
  </div>
</template>

<style scoped>
  .emblems {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .lead {
    margin: 2px 4px 8px;
    color: var(--muted);
    font-size: var(--fs-caption);
  }

  .group-head {
    margin: 10px 4px 6px;
    font-size: var(--fs-caption);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--muted);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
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
    padding: 7px 4px 6px;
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
    background: rgba(255, 255, 255, 0.05);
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

  .stats {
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
    background: rgba(0, 0, 0, 0.35);
    color: var(--accent);
    cursor: pointer;
  }

  .stats:hover {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-ink);
  }
</style>
