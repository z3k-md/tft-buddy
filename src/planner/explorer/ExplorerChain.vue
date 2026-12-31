<script setup lang="ts">
  // Explorer's filters as a chain: a line from each to the next with an "and" on it, which a click
  // turns into an "or". Those an "or" joins are in one frame. A card can be dragged to another place,
  // so that any two can be joined.
  import { computed, ref, shallowRef, watch } from 'vue';
  import { clientRect, cssZoom } from '../../ui/zoom';
  import type { CatalogIndex } from '../catalog';
  import type { Explorer } from './explorer';
  import ExplorerFilter from './ExplorerFilter.vue';

  const props = defineProps<{
    index: CatalogIndex;
    explorer: Explorer;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const { cards, join, carry } = props.explorer;

  const list = ref<HTMLElement | null>(null);
  const elements = () => [...(list.value?.querySelectorAll<HTMLElement>('.filter') ?? [])];
  // What was just added is in sight, however many there are.
  watch(
    cards,
    (now, last) => {
      if (now.length > last.length) elements().at(-1)?.scrollIntoView({ block: 'nearest' });
    },
    { flush: 'post' }
  );

  /** How far a press moves before it's a drag, in client pixels. */
  const THRESHOLD = 4;
  interface Drag {
    from: number;
    /** Its place among the others. */
    to: number;
    startY: number;
    /** How far it is from where it was, in the page's own pixels. */
    by: number;
    zoom: number;
    moved: boolean;
  }
  const drag = shallowRef<Drag | null>(null);
  /** The card it would come before; their number for after them all. */
  const before = computed(() => {
    const d = drag.value;
    if (!d?.moved || d.to === d.from) return null;
    return d.to < d.from ? d.to : d.to + 1;
  });

  function press(e: PointerEvent, from: number) {
    if (e.button !== 0 || (e.target as Element).closest('button')) return;
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const zoom = cssZoom(el);
    drag.value = { from, to: from, startY: e.clientY, by: 0, zoom, moved: false };
  }
  function move(e: PointerEvent) {
    const d = drag.value;
    if (!d) return;
    const off = e.clientY - d.startY;
    if (!d.moved && Math.abs(off) < THRESHOLD) return;
    const others = elements().filter((_, at) => at !== d.from);
    const to = others.filter((el) => {
      const r = clientRect(el);
      return r.y + r.height / 2 < e.clientY;
    }).length;
    drag.value = { ...d, to, by: off / d.zoom, moved: true };
  }
  function release() {
    const d = drag.value;
    drag.value = null;
    if (d?.moved && d.to !== d.from) carry(d.from, d.to);
  }
</script>

<template>
  <div ref="list" class="chain">
    <template v-for="(card, at) in cards" :key="at">
      <div v-if="at" class="link" :class="{ or: card.or }">
        <button
          :aria-label="`${card.or ? 'Or' : 'And'}, before filter ${at + 1}`"
          :title="card.or ? 'Either one · Click for both' : 'Both · Click for either one'"
          @click="join(at)"
        >
          {{ card.or ? 'or' : 'and' }}
        </button>
      </div>
      <ExplorerFilter
        :index="index"
        :explorer="explorer"
        :card="card"
        :at="at"
        :style-at="styleAt"
        :class="{
          up: card.or,
          down: cards[at + 1]?.or,
          carried: drag?.moved && drag.from === at,
          before: before === at,
          after: before === cards.length && at === cards.length - 1,
        }"
        :style="
          drag?.moved && drag.from === at ? { transform: `translateY(${drag.by}px)` } : undefined
        "
        @pointerdown="press($event, at)"
        @pointermove="move"
        @pointerup="release"
        @pointercancel="drag = null"
      />
    </template>
  </div>
</template>

<style scoped>
  .link {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 26px;
    /* The line from one card to the next. */
    background: linear-gradient(var(--gold-dark), var(--gold-dark)) center / 1px 100% no-repeat;
  }
  .link button {
    min-width: 42px;
    height: 18px;
    padding: 0 8px;
    border: 1px solid var(--gold-dark);
    border-radius: 9px;
    background: #121923;
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 600;
    line-height: 1;
  }
  .link button:hover {
    border-color: var(--accent);
    color: #fff;
  }
  /* Either of them is one step of the chain: one frame around both. */
  .link.or {
    border: solid var(--gold-line);
    border-width: 0 1px 0 3px;
    border-left-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .link.or button {
    border-color: var(--accent);
    background: var(--accent);
    color: #0a0f16;
  }
  .chain .up {
    border-top-width: 0;
  }
  .chain .down {
    border-bottom-width: 0;
  }
  .filter {
    position: relative;
  }
  .chain .carried {
    z-index: 2;
    border-width: 1px 1px 1px 3px;
    background-color: #1a222e;
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.6);
    cursor: grabbing;
    pointer-events: none;
  }
  /* Where the dragged one would go. */
  .before::before,
  .after::after {
    content: '';
    position: absolute;
    z-index: 3;
    left: -3px;
    right: -1px;
    height: 3px;
    background: var(--gold-bright);
  }
  .before::before {
    top: -14px;
  }
  .after::after {
    bottom: -6px;
  }
</style>
