<script setup lang="ts">
  // The open hover tooltip (tips.ts), drawn beside its anchor inside the planner: a trait's, a
  // champion's, an item's (an emblem's with its trait's under it) or, under a control, a line of what
  // it does. Pointing at a champion or an item in one opens its own beside it.
  // Without the game text (none bundled for the set) they still show names, traits and tiers.
  import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import type { GameText } from '../gametext/gamedata';
  import ItemTip from './ItemTip.vue';
  import type { HeldBy } from '../../contract';
  import type { TraitTally } from '../rules/tally';
  import TraitTip from './TraitTip.vue';
  import { besideRect, tips, type OpenTip, type TipTarget } from './tips';
  import UnitTip from './UnitTip.vue';
  import { usePlaced } from './usePlaced';

  const props = defineProps<{
    index: CatalogIndex;
    text: GameText | null;
    tallies: readonly TraitTally[];
    /** Copies in the plan by unit id. */
    inPlan: ReadonlyMap<string, number>;
    /** The items each champion does best with, by unit id. */
    preferred: Readonly<Record<string, readonly string[]>>;
    /** Who holds each item most, by item id. */
    heldBy: Readonly<Record<string, readonly HeldBy[]>>;
  }>();
  const emit = defineEmits<{
    add: [unitId: string];
    remove: [unitId: string];
  }>();

  /** What a champion's or an item's tooltip shows. */
  function unitOf(target: TipTarget | undefined) {
    const unit = target?.kind === 'unit' && props.index.unit(target.id);
    if (!unit) return null;
    return { unit, items: target.build ? (props.preferred[unit.id] ?? []) : [] };
  }
  function itemOf(target: TipTarget | undefined) {
    const item = target?.kind === 'item' && props.index.item(target.id);
    if (!item) return null;
    return { item, games: target.games, heldBy: props.heldBy[item.id] ?? [] };
  }

  const open = tips.open;
  const target = computed(() => open.value?.target);
  const unitTip = computed(() => unitOf(target.value));
  const itemTip = computed(() => itemOf(target.value));
  const traitTip = computed(() => {
    const id = target.value?.kind === 'trait' ? target.value.id : itemTip.value?.item.grants_trait;
    const trait = id && props.index.trait(id);
    if (!trait) return null;
    return { trait, count: props.tallies.find((t) => t.trait.id === trait.id)?.count ?? 0 };
  });
  const label = computed(() => (target.value?.kind === 'label' ? target.value.text : null));

  const box = ref<HTMLElement | null>(null);
  const { style, place } = usePlaced(box, () => open.value);
  // A champion added from an open trait tooltip can change its height.
  watch(
    () => props.inPlan,
    () => open.value && place()
  );

  // The one beside it, of what's pointed at in it.
  const peeked = shallowRef<OpenTip | null>(null);
  const peekUnit = computed(() => unitOf(peeked.value?.target));
  const peekItem = computed(() => itemOf(peeked.value?.target));
  const peekBox = ref<HTMLElement | null>(null);
  const { style: peekStyle } = usePlaced(peekBox, () => peeked.value);
  function peek(target: TipTarget | null, on: Element) {
    peeked.value = target && { target, rect: besideRect(on, box.value) };
  }
  watch(open, () => (peeked.value = null));

  /** What an open one is of can go from under the pointer, which the browser says nothing of. */
  const page = new MutationObserver(() => tips.look());
  watch(
    () => !!open.value,
    (up) =>
      up ? page.observe(document.body, { childList: true, subtree: true }) : page.disconnect()
  );

  /** A press anywhere else (a drag, a click on the board) closes it. */
  function onPointerDown(e: PointerEvent) {
    // Also when nothing is open yet: a press (a drag starting) cancels a tooltip about to open.
    if (!box.value?.contains(e.target as Node)) tips.close();
  }
  onMounted(() => {
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('wheel', tips.close, { passive: true });
    window.addEventListener('blur', tips.close);
  });
  onBeforeUnmount(() => {
    window.removeEventListener('pointerdown', onPointerDown, true);
    window.removeEventListener('wheel', tips.close);
    window.removeEventListener('blur', tips.close);
    tips.close();
    page.disconnect();
  });
</script>

<template>
  <div
    v-if="traitTip || unitTip || itemTip || label"
    ref="box"
    class="tip"
    :class="{ wide: !!traitTip, item: !!itemTip, says: !!label }"
    role="tooltip"
    :style="style"
    @pointerenter="tips.hold()"
    @pointerleave="tips.leave()"
  >
    <ItemTip v-if="itemTip" v-bind="itemTip" :index="index" :text="text" @peek="peek" />
    <div v-if="itemTip && traitTip" class="rule" />
    <UnitTip v-if="unitTip" v-bind="unitTip" :index="index" :text="text" @peek="peek" />
    <TraitTip
      v-if="traitTip"
      v-bind="traitTip"
      :key="traitTip.trait.id"
      :index="index"
      :text="text"
      :in-plan="inPlan"
      @add="(id) => emit('add', id)"
      @remove="(id) => emit('remove', id)"
    />
    <template v-if="label">{{ label }}</template>
  </div>
  <div
    v-if="peekUnit || peekItem"
    ref="peekBox"
    class="tip peek"
    :class="{ item: !!peekItem }"
    :style="peekStyle"
  >
    <UnitTip v-if="peekUnit" v-bind="peekUnit" :index="index" :text="text" />
    <ItemTip v-if="peekItem" v-bind="peekItem" :index="index" :text="text" />
  </div>
</template>

<style scoped>
  .tip {
    position: absolute;
    z-index: 60;
    /* As wide as this, or as its longest line that can't wrap. */
    width: min-content;
    min-width: 236px;
    padding: 10px 12px 11px;
    border: 1px solid rgba(201, 170, 113, 0.5);
    border-radius: 2px;
    background: rgba(10, 14, 19, 0.97);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.6);
    color: var(--text);
    font-size: var(--fs-small);
    line-height: 1.45;
    pointer-events: auto;
  }

  .tip.item {
    min-width: 270px;
  }

  .tip.wide {
    min-width: 310px;
  }

  .tip.peek {
    pointer-events: none;
  }

  /* The pointer goes through it to what it covers. */
  .tip.says {
    width: max-content;
    min-width: 0;
    max-width: 320px;
    padding: 5px 10px 6px;
    font-weight: 600;
    pointer-events: none;
  }
</style>

<!-- What the tooltips share. -->
<style>
  .tip .head {
    display: flex;
    align-items: center;
    gap: 7px;
    margin-bottom: 6px;
  }

  .tip .between {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
  }

  .tip .name {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--fs-body);
    font-weight: 700;
    white-space: nowrap;
  }

  .tip .aside {
    color: #c9b37a;
    font-size: var(--fs-caption);
    white-space: nowrap;
  }

  .tip p {
    margin: 0 0 5px;
  }

  .tip p:last-child {
    margin-bottom: 0;
  }

  .tip .desc {
    color: #cfd6de;
  }

  .tip .rule {
    margin: 8px 0 6px;
    border-top: 1px solid rgba(255, 255, 255, 0.1);
  }

  .tip .label {
    color: var(--muted);
  }
</style>
