<script setup lang="ts">
  // A champion's tooltip: name, role, traits, for a champion the game unlocks the level and
  // condition, and the items it's given.
  import { computed } from 'vue';
  import Art from '../../ui/Art.vue';
  import type { CatalogIndex } from '../catalog';
  import type { GameText } from './gamedata';
  import type { TipTarget } from '../../ui/tips';
  import type { CatalogUnit } from '../contract/types';
  import { useIcons } from '../../art';

  const props = defineProps<{
    index: CatalogIndex;
    text: GameText | null;
    unit: CatalogUnit;
    /** The finished items it does best with. */
    items: readonly string[];
  }>();
  const emit = defineEmits<{
    /** The pointer is on an item, or off them. */
    peek: [target: TipTarget | null, on: Element];
  }>();
  const icons = useIcons();

  const about = computed(() => props.text?.unit(props.unit.id) ?? null);
  const traits = computed(() =>
    props.unit.traits.flatMap((id) => {
      const t = props.index.trait(id);
      return t ? [{ id, name: t.name, icon: icons.trait(id, t.icon) }] : [];
    })
  );
</script>

<template>
  <div class="head between">
    <span class="name">
      {{ unit.name }}
      <svg
        v-if="about?.unlock"
        class="ulock"
        viewBox="0 0 12 12"
        width="12"
        height="12"
        aria-label="unlockable"
      >
        <path
          d="M3.5 5V3.6a2.5 2.5 0 0 1 5 0V5M2.5 5h7v5.5h-7z"
          fill="none"
          stroke="currentColor"
          stroke-width="1.2"
        />
      </svg>
    </span>
    <span v-if="about?.role" class="aside">{{ about.role }}</span>
  </div>
  <div class="traits">
    <span v-for="t in traits" :key="t.id" class="trait">
      <img v-if="t.icon" :src="t.icon" alt="" draggable="false" />{{ t.name }}
    </span>
  </div>
  <template v-if="about?.unlock">
    <div class="rule" />
    <div class="between">
      <span class="label">Unlock</span>
      <span v-if="about.unlock.level" class="level">Req. Lv {{ about.unlock.level }}</span>
    </div>
    <p v-if="about.unlock.text" class="desc">{{ about.unlock.text }}</p>
  </template>
  <template v-if="items.length">
    <div class="rule" />
    <span class="label">Preferred items</span>
    <div class="items">
      <span
        v-for="(id, k) in items"
        :key="k"
        class="item"
        :aria-label="index.nameOf(id)"
        @pointerenter="emit('peek', { kind: 'item', id }, $event.currentTarget as Element)"
        @pointerleave="emit('peek', null, $event.currentTarget as Element)"
      >
        <Art :src="icons.item(id, index.item(id)?.icon ?? null)" :label="index.nameOf(id)" />
      </span>
    </div>
  </template>
</template>

<style scoped>
  .ulock {
    color: var(--muted);
  }

  .traits {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .items {
    display: flex;
    gap: 5px;
    margin-top: 5px;
  }

  .item {
    flex: none;
    width: 32px;
    height: 32px;
    border: 1px solid var(--outline);
    border-radius: 2px;
    overflow: hidden;
  }

  .level {
    color: #f07171;
    font-size: var(--fs-caption);
  }
</style>
