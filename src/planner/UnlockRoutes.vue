<script setup lang="ts">
  // The routes to Smeech under the board (useRoutes.ts): whom to buy, who comes off the bench and
  // who sits out for the round. Pointing at one shows it on the board; Hold opens it as a board of
  // its own, for the shop to mark. A click on a champion who'd sit out keeps them on the board.
  import { computed } from 'vue';
  import type { CatalogIndex } from './catalog';
  import EmblemCounter from './EmblemCounter.vue';
  import Face from './Face.vue';
  import { plural } from './messages';
  import { TRAITS_NEEDED, type Route } from './routes';
  import TraitHex from './TraitHex.vue';
  import type { RouteList } from './useRoutes';

  const props = defineProps<{
    index: CatalogIndex;
    routes: RouteList;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{
    /** The route the pointer is on. */
    show: [route: Route | null];
    hold: [route: Route];
  }>();
  const { slots, pinned, bench, missing, found, pin, resize } = props.routes;

  const list = computed(() => found.value ?? []);
  /** The board needs no change. */
  const ready = computed(() => {
    const [best] = list.value;
    return !!best && !best.buys.length && !best.bench.length && !best.sits.length;
  });
  const verdict = computed(() => {
    if (!found.value) return '';
    const [best] = list.value;
    if (!best) return 'No short route';
    const n = best.buys.length;
    if (ready.value) return missing.value.length ? 'Still to buy' : 'Ready';
    if (!n) return 'No buys needed';
    const buys = `${n} ${plural(n, 'buy')}`;
    return list.value.length > 1 ? `${buys} each` : `Best route · ${buys}`;
  });
  /** Few enough champions to buy that their names fit. */
  const named = (route: Route) => route.buys.reduce((n, b) => n + 1 + b.or.length, 0) <= 2;
  const first = (id: string) => props.index.trait(id)?.breakpoints[0] ?? 1;
</script>

<template>
  <section class="routes" :aria-label="`Routes to ${TRAITS_NEEDED} traits`">
    <header>
      <span class="verdict">
        <b :class="{ good: list.length === 1 }">{{ verdict }}</b>
        <span v-if="ready" class="group">
          <Face v-for="id in missing" :id="id" :key="id" :index="index" />
        </span>
      </span>
      <span v-if="pinned.size" class="group">
        Keep
        <button v-for="id in pinned" :key="id" class="who" @click="pin(id)">
          <Face :id="id" :index="index" />
        </button>
      </span>
      <span v-if="bench.length" class="group bench">
        Bench <Face v-for="id in bench" :id="id" :key="id" :index="index" />
      </span>
      <span class="group" title="Team size at level 9">
        Team <EmblemCounter name="team slot" :count="slots" @adjust="resize" />
      </span>
    </header>
    <div v-if="list.length && !ready" class="list">
      <span class="head">Buy</span><span class="head">Bench</span><span class="head">Sits out</span
      ><span class="head">Traits</span><span class="head" />
      <div
        v-for="route in list"
        :key="route.team.join()"
        class="route"
        @pointerenter="emit('show', route)"
        @pointerleave="emit('show', null)"
      >
        <span class="faces">
          <span v-for="buy in route.buys" :key="buy.id" class="buy" :class="{ any: buy.or.length }">
            <template v-for="(id, i) in [buy.id, ...buy.or]" :key="id">
              <span v-if="i" class="or">or</span>
              <Face :id="id" :index="index" />
              <span v-if="named(route)" class="name">{{ index.nameOf(id) }}</span>
            </template>
          </span>
          <span v-if="!route.buys.length" class="none">–</span>
        </span>
        <span class="faces">
          <Face v-for="id in route.bench" :id="id" :key="id" :index="index" />
          <span v-if="!route.bench.length" class="none">–</span>
        </span>
        <span class="faces">
          <button
            v-for="id in route.sits"
            :key="id"
            class="who out"
            :aria-label="`Keep ${index.nameOf(id)} on the board`"
            @click="pin(id)"
          >
            <Face :id="id" :index="index" />
          </button>
          <span v-if="!route.sits.length" class="none">–</span>
        </span>
        <span class="faces traits">
          <TraitHex
            v-for="id in route.gains"
            :id="id"
            :key="id"
            :index="index"
            :count="first(id)"
            :style-at="styleAt"
            icon
          />
          <TraitHex
            v-for="id in route.losses"
            :id="id"
            :key="id"
            class="lost"
            :index="index"
            :count="first(id)"
            :style-at="styleAt"
            icon
          />
        </span>
        <button class="hold" @click="emit('hold', route)">Hold</button>
      </div>
    </div>
  </section>
</template>

<style scoped>
  .routes {
    flex: 1;
    min-height: 0;
    margin-top: 6px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  header {
    display: flex;
    align-items: center;
    gap: 16px;
    height: 32px;
    color: var(--muted);
    font-size: var(--fs-caption);
    white-space: nowrap;
  }
  .verdict {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    color: var(--text);
    font-size: var(--fs-small);
  }
  .group {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .group .face {
    width: 24px;
    height: 24px;
  }
  .bench {
    min-width: 0;
    overflow: hidden;
  }
  .who {
    padding: 0;
    border: 0;
    background: none;
  }
  .list {
    display: grid;
    grid-template-columns: max-content max-content max-content minmax(0, 1fr) max-content;
    column-gap: 16px;
    row-gap: 4px;
  }
  .head {
    color: var(--muted);
    font-size: var(--fs-caption);
    line-height: 16px;
  }
  .head:first-child {
    padding-left: 7px;
  }
  .route {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
    align-items: center;
    height: 46px;
    padding: 0 6px;
    border: 1px solid var(--line);
    background: var(--raised);
  }
  .route:hover {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .faces {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }
  /* No tooltips here: they'd cover the row, and the board shows who's who. */
  .faces .face {
    width: 32px;
    height: 32px;
    pointer-events: none;
  }
  .buy {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  /* One buy, whichever of them the shop has. */
  .any {
    padding: 2px 3px;
    background: var(--line);
  }
  .name {
    margin-right: 5px;
    font-size: var(--fs-small);
    font-weight: 600;
    white-space: nowrap;
  }
  .or,
  .none {
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .out .face {
    width: 27px;
    height: 27px;
    opacity: 0.5;
    filter: saturate(0.4);
  }
  .out:hover .face {
    opacity: 1;
    filter: none;
  }
  .traits {
    flex-wrap: wrap;
    gap: 1px 3px;
  }
  .traits .hex {
    --s: 18px;
  }
  .lost {
    opacity: 0.3;
  }
  .hold {
    height: 30px;
    padding: 0 12px;
    border-color: var(--gold-dark);
    background: none;
    color: var(--accent);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .hold:hover {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }
</style>
