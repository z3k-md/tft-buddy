<script setup lang="ts">
  // The routes to Smeech under the board (useRoutes.ts): whom to buy, who comes off the bench and
  // who sits out for the round. Pointing at one shows it on the board; Hold opens it as a board of
  // its own, for the shop to mark. A click on a champion who'd sit out keeps them on the board.
  import { computed } from 'vue';
  import type { CatalogIndex } from './catalog';
  import EmblemCounter from './EmblemCounter.vue';
  import Face from './Face.vue';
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
  const { slots, pinned, bench, missing, found, ready, verdict, pin, resize } = props.routes;

  const list = computed(() => found.value ?? []);
  /** Few enough champions that the names of those to buy fit. */
  const named = (route: Route) =>
    route.buys.reduce((n, b) => n + 1 + b.or.length, 0) <= 2 &&
    route.bench.length + route.sits.length <= 4;
  /** The buys only one champion will do for, and those there's a choice for. */
  const certain = (route: Route) => route.buys.filter((b) => !b.or.length);
  const choices = (route: Route) => route.buys.filter((b) => b.or.length);
  /** The match's Collab group isn't known, so Collab can't be counted on. */
  const lobby = computed(() => props.index.traits.some((t) => t.lobby_dependent));
  const first = (id: string) => props.index.trait(id)?.breakpoints[0] ?? 1;
</script>

<template>
  <section class="routes" :aria-label="`Routes to ${TRAITS_NEEDED} traits`">
    <header>
      <b class="verdict" :class="{ good: list.length === 1 }" role="status">{{ verdict }}</b>
      <span v-if="missing.length" class="group" title="On this board, but not yours yet">
        Not owned <Face v-for="id in missing" :id="id" :key="id" :index="index" />
      </span>
      <span v-if="pinned.size" class="group">
        Keep
        <button v-for="id in pinned" :key="id" class="who" @click="pin(id)">
          <Face :id="id" :index="index" />
        </button>
      </span>
      <span v-if="bench.length" class="group">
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
        @focusin="emit('show', route)"
        @focusout="emit('show', null)"
      >
        <span class="faces">
          <span v-if="certain(route).length" class="buy">
            <template v-for="{ id } in certain(route)" :key="id">
              <Face :id="id" :index="index" />
              <span v-if="named(route)" class="name">{{ index.nameOf(id) }}</span>
            </template>
          </span>
          <span v-for="buy in choices(route)" :key="buy.id" class="buy">
            <span v-if="certain(route).length" class="word">+</span>
            <span class="buy any">
              <span class="word">one of</span>
              <template v-for="id in [buy.id, ...buy.or]" :key="id">
                <Face :id="id" :index="index" />
                <span v-if="named(route)" class="name">{{ index.nameOf(id) }}</span>
              </template>
            </span>
          </span>
          <span v-if="!route.buys.length" class="none">–</span>
        </span>
        <span class="faces">
          <Face v-for="id in route.bench" :id="id" :key="id" :index="index" />
          <span v-if="!route.bench.length" class="none">–</span>
        </span>
        <span class="faces">
          <button
            v-for="(id, i) in route.sits"
            :key="i"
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
        <button
          class="hold"
          :aria-label="`Hold the route with ${route.buys.map((b) => index.nameOf(b.id)).join(', ') || 'no buys'}`"
          @click="emit('hold', route)"
        >
          Hold
        </button>
      </div>
    </div>
    <p v-if="lobby && list.length" class="lobby">Collab not known yet, so not counted</p>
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
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 16px;
    min-height: 32px;
    color: var(--muted);
    font-size: var(--fs-caption);
    white-space: nowrap;
  }
  .verdict {
    flex: 1;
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
  .who {
    padding: 0;
    border: 0;
    background: none;
  }
  .list {
    display: grid;
    /* These wrap before the traits get too narrow. */
    grid-template-columns:
      minmax(min-content, max-content) minmax(40px, max-content) minmax(56px, max-content)
      minmax(84px, 1fr) max-content;
    column-gap: 12px;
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
    min-height: 46px;
    padding: 4px 6px;
    border: 1px solid var(--line);
    background: var(--raised);
  }
  .route:hover {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .faces {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 5px;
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
    white-space: nowrap;
  }
  /* One buy, whichever of them the shop has. */
  .any {
    gap: 3px;
    padding: 2px 3px 2px 6px;
    background: var(--line);
  }
  .name {
    margin-right: 5px;
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .word,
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
    gap: 1px 3px;
  }
  .traits .hex {
    --s: 18px;
  }
  .lobby {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: var(--fs-caption);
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
