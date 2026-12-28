<script setup lang="ts">
  // Every shared trait of the set, origins then classes (one list when the catalog doesn't tell
  // them apart), each by name: its hexagon in the tier's colour, the plan's count, the
  // breakpoints with the reached one lit, and "+1 → n" when one more unit reaches the next. The
  // plan's traits are lit; the rest wait in grey. Hovering lights the trait's units on the board;
  // a click pins it, which also filters the champions to its units. A trait counting an emblem
  // the player holds says so; emblems are held and dropped in the Emblems tab.
  import { computed } from 'vue';
  import TraitIcon from './TraitIcon.vue';
  import { TRAIT_KINDS, type CatalogIndex } from './catalog';
  import { styleVar, type TraitTally } from './tally';
  import type { CatalogTrait } from './types';
  import { tips } from './tips';

  const props = defineProps<{
    index: CatalogIndex;
    /** The plan's tallies. */
    tallies: TraitTally[];
    pinned: string | null;
  }>();
  const emit = defineEmits<{
    hover: [id: string | null];
    pin: [id: string];
  }>();

  /** A trait the plan doesn't have yet, tallied at nothing. */
  function none(trait: CatalogTrait): TraitTally {
    const next = trait.breakpoints[0] ?? null;
    return {
      trait,
      count: 0,
      tier: 0,
      style: 0,
      next,
      toNext: next,
      lobby: trait.lobby_dependent,
      contributors: [],
      bonus: 0,
    };
  }

  const groups = computed(() => {
    const byId = new Map(props.tallies.map((t) => [t.trait.id, t]));
    const kinds = props.index.hasKinds ? TRAIT_KINDS : ([[null, 'Traits']] as const);
    return kinds.map(([kind, label]) => {
      const rows = props.index.shared(kind).map((t) => byId.get(t.id) ?? none(t));
      return { key: kind ?? 'all', label, rows, active: rows.filter((t) => t.tier > 0).length };
    });
  });
</script>

<template>
  <div class="traits" @pointerleave="emit('hover', null)">
    <template v-for="g in groups" :key="g.key">
      <div class="group-head">
        {{ g.label }}
        <span v-if="g.active" class="active">{{ g.active }} active</span>
      </div>
      <div
        v-for="t in g.rows"
        :key="t.trait.id"
        class="trait"
        role="button"
        :class="[
          `style-${t.style}`,
          { pinned: pinned === t.trait.id, near: t.tier === 0 && t.count > 0 && t.toNext === 1 },
        ]"
        :style="{ '--c': styleVar(t.style) }"
        :title="
          t.lobby
            ? `${t.trait.name}: this game's group isn't known yet; only fixed units counted`
            : undefined
        "
        @pointerenter="
          emit('hover', t.trait.id);
          tips.enter({ kind: 'trait', id: t.trait.id }, $event.currentTarget as Element);
        "
        @pointerleave="tips.leave()"
        @click="emit('pin', t.trait.id)"
      >
        <span class="hex">
          <TraitIcon :id="t.trait.id" :icon="t.trait.icon" />
        </span>
        <span class="count">{{ t.count || '' }}</span>
        <span class="body">
          <span class="name">
            {{ t.trait.name }}
            <span v-if="t.lobby" class="lobby" aria-label="lobby-dependent">LOBBY</span>
          </span>
          <span class="bps">
            <template v-for="(b, i) in t.trait.breakpoints" :key="b">
              <span v-if="i" class="sep">›</span>
              <span :class="{ hit: i === t.tier - 1, past: i < t.tier - 1 }">{{ b }}</span>
            </template>
          </span>
        </span>
        <span class="end">
          <span v-if="t.count && t.toNext === 1" class="next">+1 → {{ t.next }}</span>
          <span v-if="t.bonus" class="held" title="Points from emblems">+{{ t.bonus }}</span>
        </span>
      </div>
    </template>
  </div>
</template>

<style scoped>
  .traits {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
  }

  .trait {
    --c: #2a323e;
    --glyph: #8d98a7;
    display: grid;
    grid-template-columns: auto 18px 1fr auto;
    align-items: center;
    gap: 7px;
    width: 100%;
    padding: 4px 8px 4px 6px;
    border: 1px solid transparent;
    border-radius: 2px;
    background: transparent;
    text-align: left;
    cursor: pointer;
    transition:
      background-color 80ms,
      border-color 80ms;
  }

  .trait:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.045);
    border-color: transparent;
  }

  .trait.pinned {
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
  }

  .hex {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 27px;
    clip-path: var(--hex-clip);
    background: var(--c);
  }

  .style-0 .hex {
    background: #222a35;
  }

  .hex img {
    width: 16px;
    height: 16px;
    object-fit: contain;
  }

  .trait:not(.style-0) .hex img {
    filter: brightness(0);
    opacity: 0.82;
  }

  .style-0 .hex img {
    opacity: 0.55;
  }

  .count {
    font-size: var(--fs-body);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  .body {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.15;
  }

  .name {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: var(--fs-small);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .lobby {
    padding: 0 4px;
    border-radius: 2px;
    background: rgba(196, 181, 253, 0.16);
    color: var(--coach);
    font-size: var(--fs-micro);
    font-weight: 700;
    letter-spacing: 0.06em;
  }

  .bps {
    font-size: var(--fs-caption);
    color: var(--faint);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .bps .sep {
    margin: 0 3px;
    opacity: 0.6;
  }

  .bps .past {
    color: var(--muted);
  }

  .bps .hit {
    color: var(--text);
    font-weight: 700;
  }

  .style-0 .count,
  .style-0 .name {
    color: var(--muted);
  }

  .end {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .next {
    font-size: var(--fs-caption);
    font-weight: 600;
    color: var(--accent);
    white-space: nowrap;
  }

  .held {
    padding: 0 5px;
    border: 1px solid color-mix(in srgb, var(--accent) 50%, transparent);
    border-radius: 2px;
    color: var(--accent);
    font-size: var(--fs-micro);
    font-weight: 700;
  }

  .group-head {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 14px 6px 4px;
    font-size: var(--fs-caption);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--muted);
  }

  .group-head:first-child {
    margin-top: 2px;
  }

  .group-head .active {
    color: var(--accent);
    font-weight: 600;
    letter-spacing: 0.02em;
    text-transform: none;
  }
</style>
