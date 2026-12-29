<script setup lang="ts">
  // A champion in one of the tabs' lists: its traits, those it would take to their next breakpoint
  // lit with it, or the items it holds, then how the games with it went. A click puts it on the
  // board or takes it off, Ctrl and a click searches for it.
  import { computed } from 'vue';
  import type { CatalogIndex } from './catalog';
  import Delta from './Delta.vue';
  import Face from './Face.vue';
  import ItemRow from './ItemRow.vue';
  import { fmtShare } from './stats';
  import TraitIcon from './TraitIcon.vue';
  import type { Hex } from './types';
  import { useUnitDrag } from './useUnitDrag';

  const props = defineProps<{
    index: CatalogIndex;
    id: string;
    average: number | null;
    than: number | null;
    /** Of the games searched, how many have it. */
    share: number;
    onBoard: boolean;
    steps: ReadonlyMap<string, number>;
    /** Its usual build, in place of its traits. */
    items?: readonly string[];
    /** The ones among those that were searched for. */
    own?: readonly string[];
  }>();
  const emit = defineEmits<{
    add: [hex: Hex | null];
    remove: [];
    ask: [];
  }>();

  const drag = useUnitDrag(
    () => props.id,
    () => !props.onBoard,
    (hex) => emit('add', hex)
  );
  function click(e: MouseEvent) {
    if (!drag.clicked()) return;
    if (e.ctrlKey || e.metaKey) emit('ask');
    else if (props.onBoard) emit('remove');
    else emit('add', null);
  }
  const traits = computed(() =>
    (props.index.unit(props.id)?.traits ?? []).flatMap((id) => {
      const trait = props.index.trait(id);
      const step = props.onBoard ? undefined : props.steps.get(id);
      return trait && !trait.unique ? [{ ...trait, step }] : [];
    })
  );
</script>

<template>
  <div
    class="champion"
    :class="{ mine: onBoard }"
    role="button"
    :aria-pressed="onBoard"
    v-on="drag.presses"
    @click="click"
    @contextmenu.prevent="onBoard && emit('remove')"
  >
    <Face :id="id" :index="index" />
    <span class="name">{{ index.nameOf(id) }}</span>
    <ItemRow v-if="items" :index="index" :items="items" :own="own" />
    <span v-else class="traits">
      <span
        v-for="t in traits"
        :key="t.id"
        class="trait"
        :class="{ step: t.step }"
        :title="t.step ? `Makes ${t.step} ${t.name}` : t.name"
        >{{ t.step }}<TraitIcon :id="t.id" :icon="t.icon"
      /></span>
    </span>
    <Delta :of="average" :than="than" />
    <span class="share">{{ fmtShare(share) }}</span>
    <span class="mark" aria-hidden="true">{{ onBoard ? '✓' : '＋' }}</span>
  </div>
</template>

<style scoped>
  .champion {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 38px;
    padding: 0 4px;
    border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
    cursor: pointer;
  }
  .champion:hover {
    background: var(--hover);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: var(--fs-small);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mine .face {
    border-color: var(--picked);
  }
  .items {
    --i: 24px;
  }
  .traits {
    display: flex;
    gap: 7px;
  }
  .trait {
    display: flex;
    align-items: center;
    gap: 2px;
    font-size: var(--fs-caption);
    font-weight: 700;
  }
  .trait img {
    width: 16px;
    height: 16px;
    filter: brightness(0) invert(0.85);
    opacity: 0.42;
  }
  .step {
    color: var(--gold-bright);
  }
  .step img {
    filter: brightness(0) invert(0.86) sepia(0.7) saturate(2.6) hue-rotate(-4deg);
    opacity: 1;
  }
  .delta {
    width: 44px;
    text-align: right;
  }
  .share {
    width: 32px;
    color: var(--muted);
    font-size: var(--fs-caption);
    text-align: right;
  }
  .mark {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border: 1px solid var(--gold-line);
    color: var(--accent);
    font-size: 11px;
    font-weight: 800;
  }
  .champion:hover .mark {
    border-color: var(--accent);
  }
  .mine .mark {
    border-color: var(--picked);
    color: var(--picked);
    font-size: 14px;
  }
</style>
