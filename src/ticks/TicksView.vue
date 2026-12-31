<script setup lang="ts">
  // The tick boxes on marked shop cards: an empty box beside "2★" on each mark's frame. A click
  // ticks the champion off, and the shop stops marking it for the rest of the match. Rust places
  // the window and cuts it down to the boxes (src-tauri/src/windows/ticks.rs); its window is never
  // activated, so a click leaves TFT the keyboard.
  import { onMounted, shallowRef } from 'vue';
  import { invoke } from '../perf';
  import { listen } from '@tauri-apps/api/event';
  import { useSubscriptions } from '../lifecycle';
  import { COMMANDS, type DoneArgs } from '../planner/contract/types';
  import { BOXES_EVENT, createAim, type TickBox } from './ticks';

  const boxes = shallowRef<TickBox[]>([]);
  const aim = createAim();
  const keep = useSubscriptions();

  onMounted(
    () =>
      void keep(
        listen<TickBox[]>(BOXES_EVENT, (e) => {
          aim.show(e.payload, performance.now());
          boxes.value = e.payload;
        })
      )
  );

  // On the press, not the release: during a roll-down a click is quick, and the box may be gone
  // by the time the button comes up.
  function press(e: PointerEvent, box: TickBox) {
    if (e.button !== 0 || !aim.meant(box.index, performance.now())) return;
    const args: DoneArgs = { unit_id: box.unit_id, done: true };
    void invoke(COMMANDS.done, { args });
  }

  const pct = (n: number) => `${n * 100}%`;
</script>

<template>
  <div class="ticks">
    <button
      v-for="b in boxes"
      :key="b.index"
      class="tick"
      :class="{ colored: b.flag }"
      :style="{
        left: pct(b.x),
        top: pct(b.y),
        width: pct(b.w),
        height: pct(b.h),
        '--flag': b.flag ? `var(--flag-${b.flag})` : undefined,
      }"
      aria-label="Ticked off: stop marking this champion"
      @pointerdown="press($event, b)"
    >
      <span class="box" /><span>2★{{ b.ambiguous ? '?' : '' }}</span>
    </button>
  </div>
</template>

<style scoped>
  .ticks {
    position: absolute;
    inset: 0;
    overflow: hidden;
    /* The window is as tall as one box, 42px of a 1440-tall game. */
    container-type: size;
    --u: calc(100cqh / 42);
  }

  /* As the mark's frame (overlay/ShopMarks.vue): its gold, its black hairline. */
  .tick {
    position: absolute;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: calc(var(--u) * 6);
    padding: 0;
    border: calc(var(--u) * 2) solid rgba(0, 0, 0, 0.85);
    border-radius: 0 0 0 calc(var(--u) * 10);
    background: linear-gradient(180deg, var(--gold-bright), var(--accent) 60%, var(--gold-dark));
    color: var(--accent-ink);
    font-size: calc(var(--u) * 20);
    font-weight: 800;
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
  }

  .tick:hover {
    background: var(--gold-bright);
  }

  .tick.colored {
    background: var(--flag);
  }

  .tick.colored:hover {
    background: color-mix(in srgb, var(--flag) 70%, #fff);
  }

  .box {
    width: calc(var(--u) * 18);
    height: calc(var(--u) * 18);
    border: calc(var(--u) * 2.5) solid var(--accent-ink);
    border-radius: calc(var(--u) * 4);
    background: rgba(255, 255, 255, 0.35);
  }

  .tick:active .box {
    background: var(--accent-ink);
  }
</style>
