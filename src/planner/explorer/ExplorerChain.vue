<script setup lang="ts">
  // Explorer's filters as a chain: a line from each to the next with an "and" on it, which a click
  // turns into an "or". Those an "or" joins are in one bracket. A card can be dragged to another
  // place, so that any two can be joined.
  import { computed, ref, shallowRef, watch } from 'vue';
  import { clientRect, cssZoom } from '../../ui/zoom';
  import type { CatalogIndex } from '../catalog';
  import { brackets } from './cards';
  import type { Explorer } from './explorer';
  import ExplorerFilter from './ExplorerFilter.vue';
  import ExplorerWire from './ExplorerWire.vue';

  const props = defineProps<{
    index: CatalogIndex;
    explorer: Explorer;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{ pick: [at: number, opener: HTMLElement] }>();
  const { cards, join, flip, carry } = props.explorer;
  const groups = computed(() => brackets(cards.value));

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
  /** The press that's ending was a drag, not a click on what it started on. */
  let dragged = false;
  /** The card it would come before; their number for after them all. */
  const before = computed(() => {
    const d = drag.value;
    if (!d?.moved || d.to === d.from) return null;
    return d.to < d.from ? d.to : d.to + 1;
  });

  function press(e: PointerEvent, from: number) {
    if (e.button !== 0) return;
    const zoom = cssZoom(e.currentTarget as HTMLElement);
    drag.value = { from, to: from, startY: e.clientY, by: 0, zoom, moved: false };
  }
  function move(e: PointerEvent) {
    const d = drag.value;
    if (!d) return;
    // Let go of outside the card, before it was a drag.
    if (!e.buttons) return void (drag.value = null);
    const off = e.clientY - d.startY;
    if (!d.moved) {
      if (Math.abs(off) < THRESHOLD) return;
      // Not sooner, or the card would be clicked and not the button on it.
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
      dragged = true;
    }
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
    setTimeout(() => (dragged = false));
    if (d?.moved && d.to !== d.from) carry(d.from, d.to);
  }
  function cancel() {
    drag.value = null;
    dragged = false;
  }
</script>

<template>
  <div ref="list" class="chain" @click.capture="dragged && $event.stopPropagation()">
    <template v-for="group in groups" :key="group[0]">
      <ExplorerWire
        :gate="group[0] ? 'and' : null"
        :not="group.length === 1 && cards[group[0]].without"
        @join="join(group[0])"
        @flip="flip(group[0])"
      />
      <div :class="{ bracket: group.length > 1 }">
        <template v-for="(at, nth) in group" :key="at">
          <ExplorerWire
            v-if="group.length > 1"
            :gate="nth ? 'or' : null"
            :not="cards[at].without"
            @join="join(at)"
            @flip="flip(at)"
          />
          <ExplorerFilter
            :index="index"
            :explorer="explorer"
            :card="cards[at]"
            :at="at"
            :style-at="styleAt"
            :class="{
              carried: drag?.moved && drag.from === at,
              before: before === at,
              after: before === cards.length && at === cards.length - 1,
            }"
            :style="
              drag?.moved && drag.from === at
                ? { transform: `translateY(${drag.by}px)` }
                : undefined
            "
            @pick="(opener) => emit('pick', at, opener)"
            @pointerdown="press($event, at)"
            @pointermove="move"
            @pointerup="release"
            @pointercancel="cancel"
          />
        </template>
      </div>
    </template>
  </div>
</template>

<style scoped>
  .chain {
    --either: #4fb6e8;
  }
  /* Those an "or" joins are one step of the chain. */
  .bracket {
    position: relative;
    padding: 8px 0 8px 13px;
  }
  .bracket::before {
    content: '';
    position: absolute;
    inset: 0 auto 0 0;
    width: 7px;
    border: 2px solid var(--either);
    border-right: 0;
    border-radius: 4px 0 0 4px;
  }
  .filter {
    position: relative;
  }
  .chain .carried {
    z-index: 2;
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
    left: -1px;
    right: -1px;
    height: 3px;
    background: var(--gold-bright);
  }
  .before::before {
    top: -5px;
  }
  .after::after {
    bottom: -5px;
  }
</style>
