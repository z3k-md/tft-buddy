<script setup lang="ts">
  // The top of Explorer's page: a labelled line each for the traits' breakpoints side by side, what
  // the components make, who holds the items, who carries, and the champions' builds. A click
  // searches for that too.
  import { computed } from 'vue';
  import Average from './Average.vue';
  import type { CatalogIndex } from './catalog';
  import Delta from './Delta.vue';
  import Face from './Face.vue';
  import ItemRow from './ItemRow.vue';
  import { fmtCount } from './stats';
  import type { Explored, ItemHolder, Term } from './statsTypes';
  import { itemTerm, unitTerm } from './terms';
  import TraitHex from './TraitHex.vue';

  const props = defineProps<{
    index: CatalogIndex;
    explored: Explored;
    /** The terms it's the answer for. */
    terms: readonly Term[];
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{ toggle: [term: Term] }>();

  const typed = computed(() => props.terms.flatMap((t) => (t.kind === 'item' ? [t.id] : [])));
  const champions = computed(() => props.terms.flatMap((t) => (t.kind === 'unit' ? [t.id] : [])));
  const one = computed(() => props.explored.builds.length === 1);
  /** Who holds each item typed, unless what the components make says enough. */
  const held = computed(() => {
    const { held, builds, slams } = props.explored;
    if (builds.length && slams.length) return [];
    const room = builds.length ? 4 : 6;
    return held.slice(0, 3).map((h) => ({ ...h, holders: h.holders.slice(0, room) }));
  });
  const people = computed((): { item: string | null; holders: ItemHolder[] }[] => [
    ...held.value.map((h) => ({ item: h.item_id, holders: h.holders })),
    ...(props.explored.carries.length ? [{ item: null, holders: props.explored.carries }] : []),
  ]);
  const items = computed(() =>
    one.value && !props.explored.slams.length ? props.explored.builds[0].items : []
  );
  const any = computed(() => {
    const { depths, slams, builds } = props.explored;
    return depths.length + slams.length + people.value.length + builds.length > 0;
  });
  const games = (n: number) => `${fmtCount(n)} games`;
</script>

<template>
  <section v-if="any" class="box">
    <div v-for="d in explored.depths" :key="d.trait_id" class="line">
      <h3>{{ index.trait(d.trait_id)?.name }}</h3>
      <div class="depths" :class="{ many: d.steps.length > 4 }">
        <button
          v-for="s in d.steps"
          :key="s.count"
          class="depth"
          :aria-pressed="s.count === d.picked"
          :title="games(s.boards)"
          @click="emit('toggle', { kind: 'trait', id: d.trait_id, count: s.count })"
        >
          <TraitHex :id="d.trait_id" :index="index" :count="s.count" :style-at="styleAt" />
          <Average :of="s.average" />
          <Delta :of="s.average" :than="d.without" />
          <span class="muted">{{ fmtCount(s.boards) }}</span>
        </button>
      </div>
    </div>
    <div v-if="explored.slams.length" class="line">
      <h3>Slams</h3>
      <div class="run">
        <button
          v-for="s in explored.slams"
          :key="s.item_id"
          class="bit"
          :title="games(s.boards)"
          @click="emit('toggle', itemTerm(index, s.item_id))"
        >
          <Face :id="s.item_id" :index="index" />
          <Delta :of="s.average" :than="explored.average" />
        </button>
      </div>
    </div>
    <div v-for="(p, i) in people" :key="i" class="line">
      <h3 v-if="p.item"><Face :id="p.item" :index="index" class="own" />Held by</h3>
      <h3 v-else>Carries</h3>
      <div class="run">
        <button
          v-for="h in p.holders"
          :key="h.unit_id"
          class="bit"
          :title="games(h.boards)"
          @click="emit('toggle', unitTerm(index, h.unit_id))"
        >
          <Face :id="h.unit_id" :index="index" :carry="champions.includes(h.unit_id)" />
          <ItemRow
            v-if="h.item_ids.length"
            :index="index"
            :items="h.item_ids"
            :own="p.item ? [p.item] : []"
          />
          <Delta :of="h.average" :than="explored.average" />
        </button>
      </div>
    </div>
    <div v-for="b in explored.builds" :key="b.unit_id" class="line">
      <h3 v-if="one">Best builds</h3>
      <h3 v-else><Face :id="b.unit_id" :index="index" carry />Builds</h3>
      <div class="run">
        <span v-for="(x, i) in b.builds" :key="i" class="bit">
          <ItemRow :index="index" :items="x.item_ids" :own="typed" />
          <Delta :of="x.average" :than="b.average" />
          <span class="muted">{{ fmtCount(x.boards) }} games</span>
        </span>
      </div>
    </div>
    <div v-if="items.length" class="line">
      <h3>Best items</h3>
      <div class="run">
        <button
          v-for="i in items"
          :key="i.item_id"
          class="bit"
          :title="games(i.boards)"
          @click="emit('toggle', itemTerm(index, i.item_id))"
        >
          <Face :id="i.item_id" :index="index" />
          <Delta :of="i.average" :than="explored.builds[0].average" />
        </button>
      </div>
    </div>
  </section>
</template>

<style scoped>
  .line {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    min-height: 32px;
  }
  .line + .line {
    margin-top: 5px;
  }
  h3 {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    width: 134px;
  }
  .run {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    gap: 5px 22px;
    min-width: 0;
  }
  .bit {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .own {
    border-color: var(--gold-bright);
    box-shadow: 0 0 0 1px var(--gold-bright);
  }
  button.bit:hover > .face {
    border-color: var(--gold-bright);
  }
  .depths {
    display: flex;
    flex: 1;
    gap: 7px;
    min-width: 0;
  }
  .depth {
    display: flex;
    flex: 0 1 210px;
    align-items: center;
    justify-content: center;
    gap: 9px;
    min-width: 0;
    height: 34px;
    background: var(--raised);
    border: 1px solid var(--line);
  }
  .depth .average {
    font-size: 18px;
  }
  .depth:hover {
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    border-color: var(--gold-dark);
  }
  .depth[aria-pressed='true'] {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .many .muted {
    display: none;
  }
</style>
