<script setup lang="ts">
  // An item's tooltip, as the game shows it: its art, name, recipe and stats, then what it does.
  // Under them, who holds it most, or whom an artifact or a radiant does most for, each with how it
  // changes their placement.
  import { computed } from 'vue';
  import Art from '../../ui/Art.vue';
  import { costVar, type CatalogIndex } from '../catalog';
  import type { GameText } from './gamedata';
  import { plural } from '../messages';
  import { fmtCount, fmtDelta, tone } from '../stats';
  import StatIcon from '../parts/StatIcon.vue';
  import type { HeldBy } from '../contract/statsTypes';
  import TipText from './TipText.vue';
  import type { TipTarget } from '../../ui/tips';
  import type { CatalogItem } from '../contract/types';
  import { useIcons } from '../../art';

  const props = defineProps<{
    index: CatalogIndex;
    text: GameText | null;
    item: CatalogItem;
    heldBy: readonly HeldBy[];
    /** The games what was hovered counts. */
    games?: number;
  }>();
  const emit = defineEmits<{
    /** The pointer is on a champion, or off them. */
    peek: [target: TipTarget | null, on: Element];
  }>();
  const icons = useIcons();

  const tip = computed(() => props.text?.item(props.item.id) ?? null);
  /** A component's text only says its stat again. */
  const desc = computed(() =>
    props.item.kind === 'component' && tip.value?.stats.length ? [] : (tip.value?.desc ?? [])
  );
  const src = computed(() => {
    const { id, icon, kind } = props.item;
    return kind === 'emblem' ? icons.emblem(id, icon) : icons.item(id, icon);
  });
  const recipe = computed(() =>
    (props.item.components ?? []).map((id) => ({
      name: props.index.nameOf(id),
      src: icons.item(id, props.index.item(id)?.icon ?? null),
    }))
  );
  const KINDS: Partial<Record<CatalogItem['kind'], string>> = {
    artifact: 'Artifact',
    radiant: 'Radiant',
    emblem: 'Can’t be crafted',
  };
  const listed = computed(() =>
    ['artifact', 'radiant'].includes(props.item.kind) ? 'Best on' : 'Held by'
  );
  const holders = computed(() =>
    props.heldBy.flatMap((h) => {
      const unit = props.index.unit(h.unit_id);
      return unit ? [{ ...h, unit, src: icons.unit(unit.id, unit.icon) }] : [];
    })
  );
</script>

<template>
  <div class="top">
    <span class="art-box"><Art :src="src" :label="item.name" /></span>
    <div class="what">
      <div class="between">
        <span class="name">{{ item.name }}</span>
        <span v-if="recipe.length" class="recipe">
          <template v-for="(c, i) in recipe" :key="i">
            <span v-if="i" class="label">+</span>
            <span class="part" :aria-label="c.name"><Art :src="c.src" :label="c.name" /></span>
          </template>
        </span>
        <span v-else-if="KINDS[item.kind]" class="aside">{{ KINDS[item.kind] }}</span>
      </div>
      <div v-if="tip?.stats.length" class="stats">
        <span v-for="s in tip.stats" :key="s.stat"><StatIcon :stat="s.stat" />{{ s.value }}</span>
      </div>
    </div>
  </div>
  <p v-for="(p, i) in desc" :key="i" class="desc"><TipText :spans="p" /></p>
  <template v-if="holders.length || games">
    <div class="rule" />
    <div class="between">
      <span class="label">{{ holders.length ? listed : '' }}</span>
      <span v-if="games" class="games">{{ fmtCount(games) }} {{ plural(games, 'game') }}</span>
    </div>
    <div v-if="holders.length" class="holders">
      <span
        v-for="h in holders"
        :key="h.unit_id"
        class="holder"
        :style="{ '--c': costVar(h.unit.cost) }"
        :aria-label="h.unit.name"
        @pointerenter="
          emit('peek', { kind: 'unit', id: h.unit_id }, $event.currentTarget as Element)
        "
        @pointerleave="emit('peek', null, $event.currentTarget as Element)"
      >
        <span class="face"><Art :src="h.src" :label="h.unit.name" /></span>
        <b :class="tone(h.delta)">{{ fmtDelta(h.delta) }}</b>
      </span>
    </div>
  </template>
</template>

<style scoped>
  .top {
    display: flex;
    align-items: center;
    gap: 9px;
    margin-bottom: 7px;
  }

  .art-box {
    flex: none;
    width: 40px;
    height: 40px;
    border: 1px solid var(--gold-dark);
    border-radius: 2px;
    overflow: hidden;
  }

  .what {
    flex: 1;
  }

  /* On one line however many there are: the tooltip widens for them. */
  .stats {
    display: flex;
    gap: 11px;
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
  }

  .stats > span,
  .recipe {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .recipe {
    flex: none;
    align-self: center;
    gap: 3px;
    line-height: 1;
  }

  .part {
    width: 20px;
    height: 20px;
    border: 1px solid var(--outline);
    border-radius: 2px;
    overflow: hidden;
  }

  /* Some of it is all an item says. */
  .desc :deep(.t-rules) {
    color: var(--muted);
  }

  .games {
    color: var(--muted);
    font-size: var(--fs-caption);
    white-space: nowrap;
  }

  .holders {
    display: flex;
    gap: 7px;
    margin-top: 5px;
  }

  .holder {
    display: grid;
    justify-items: center;
    min-width: 38px;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    line-height: 17px;
  }

  .face {
    width: 34px;
    height: 34px;
    border: 1.5px solid var(--c);
    border-radius: 2px;
    overflow: hidden;
  }
</style>
