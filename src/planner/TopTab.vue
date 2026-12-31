<script setup lang="ts">
  // The Top tab, up while something is searched: the first few of what each of the others has on
  // it. What a champion would change on the player's board comes first, then the comps; then, by what is searched, who holds what in the comp named, a
  // trait's champions, what components make, who holds an item, and a champion's items, artifacts,
  // radiants and emblems.
  import { computed, toRef } from 'vue';
  import type { PlannerBridge } from './bridge';
  import BuildRow from './BuildRow.vue';
  import type { CatalogIndex } from './catalog';
  import ChampionLists from './ChampionLists.vue';
  import type { CompList, ListedComp } from './compList';
  import CompRow from './CompRow.vue';
  import Face from './Face.vue';
  import type { Finder, FinderTab } from './finder';
  import { useFit, type BoardChange } from './fit';
  import Glyph from './Glyph.vue';
  import ItemGrid from './ItemGrid.vue';
  import { emblemsOn, useItemList } from './itemList';
  import ItemRow from './ItemRow.vue';
  import { plural } from './messages';
  import { planFaces } from './plans';
  import type { PlanView } from './planView';
  import RankedComp from './RankedComp.vue';
  import RosterGrid from './RosterGrid.vue';
  import SectionHead from './SectionHead.vue';
  import type { Shown } from './shown';
  import { fmtCount, fmtDelta, THIN, tone } from './stats';
  import type { OverviewPack, StatsOverview } from './statsTypes';
  import { itemTerm, unitsOf, unitTerm } from './terms';
  import { tips } from './tips';
  import type { PlanActions } from './usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    comps: Shown<CompList>;
    /** The comp tried on the board, by its place in the list. */
    previewed: string | null;
    overview: StatsOverview | null;
    pack: OverviewPack | null;
    actions: PlanActions;
    bridge: PlannerBridge;
  }>();
  const emit = defineEmits<{
    /** The tab with the rest of a section. */
    go: [tab: FinderTab];
    open: [planId: string];
    preview: [comp: ListedComp];
    openComp: [comp: ListedComp];
    light: [traitId: string | null];
  }>();
  const { question, hit, par, toggle } = props.finder;
  const { top, marked } = props.comps;
  const { builds, items, artifacts, radiants, slams, known, pick, letGo } = useItemList({
    index: () => props.index,
    pack: toRef(props, 'pack'),
    bridge: props.bridge,
    finder: props.finder,
  });

  const changes = useFit({
    plan: () => props.plan,
    pack: toRef(props, 'pack'),
    bridge: props.bridge,
    finder: props.finder,
  });
  const make = ({ into, out }: BoardChange) =>
    out ? props.actions.replaceUnit(out, into) : props.actions.addUnit(into);
  function changeLabel({ into, out, size }: BoardChange) {
    const name = props.index.nameOf(into);
    return out ? `${name} for ${props.index.nameOf(out)}` : `${name} as ${size}th unit`;
  }

  const BUILDS = 2;
  /** One row of them. */
  const ITEMS = 9;
  const EMBLEMS = 3;

  const units = computed(() => unitsOf(question.value).map((u) => u.id));
  const searched = computed(() => new Set(units.value));
  const markedId = computed(() => {
    const row = marked.value;
    return row && ('board' in row ? row.board.id : row.comp.id);
  });

  /** Who holds what in the comp named, once the search has it. */
  const team = computed(() => {
    const [comp] = top.value.comps;
    if (!comp || comp.key !== hit.value?.comp) return null;
    const holders = [...comp.items].filter(([, held]) => held.length);
    return holders.length ? { name: comp.name, holders } : null;
  });
  const traits = computed(() =>
    question.value.flatMap((t) => (t.kind === 'trait' ? (props.index.trait(t.id) ?? []) : []))
  );
  /** Each champion's builds, and for one alone the items that do most for it. */
  const its = computed(() => {
    const alone = units.value.length === 1;
    const best = items.value.filter((i) => i.delta !== null && i.games >= THIN).slice(0, ITEMS);
    const plain = question.value.length === 1 && !hit.value?.comp;
    return units.value
      .map((id) => ({
        id,
        title: plain ? 'Items' : `${props.index.nameOf(id)} items`,
        rows: builds.value.find((b) => b.unit_id === id)?.rows.slice(0, BUILDS) ?? [],
        best: alone ? best : [],
      }))
      .filter((u) => u.rows.length || u.best.length);
  });
  const special = computed(() =>
    [
      { title: 'Artifacts', rows: artifacts.value.slice(0, ITEMS) },
      { title: 'Radiants', rows: radiants.value.slice(0, ITEMS) },
    ].filter((g) => g.rows.length)
  );
  const held = computed(() => question.value.flatMap((t) => (t.kind === 'item' ? [t.id] : [])));
  const emblems = computed(() => {
    const [unit, ...more] = units.value;
    if (!unit || more.length || hit.value?.comp) return [];
    return emblemsOn(props.index, props.pack, unit).slice(0, EMBLEMS);
  });
  const ask = (id: string) => toggle(unitTerm(props.index, id));
</script>

<template>
  <div>
    <template v-if="changes.length">
      <SectionHead title="On your board" />
      <div class="cells changes">
        <button
          v-for="c in changes"
          :key="c.out ?? ''"
          :class="{ thin: c.games < THIN }"
          :title="`${changeLabel(c)} · ${fmtCount(c.games)} games`"
          :aria-label="changeLabel(c)"
          @click="make(c)"
        >
          <template v-if="c.out">
            <Face :id="c.out" :index="index" />
            <span class="muted" aria-hidden="true">→</span>
          </template>
          <span v-else class="nth">{{ c.size }}th</span>
          <Face :id="c.into" :index="index" />
          <b :class="tone(c.delta)">{{ fmtDelta(c.delta) }}</b>
        </button>
      </div>
    </template>
    <template v-if="top.saved.length || top.comps.length">
      <SectionHead :title="top.title || 'Saved'">
        <button
          v-if="top.total > top.saved.length + top.comps.length"
          class="all"
          @click="emit('go', 'comps')"
        >
          All {{ top.total }} ›
        </button>
      </SectionHead>
      <CompRow
        v-for="p in top.saved"
        :key="p.id"
        :index="index"
        :name="p.name"
        :unit-ids="planFaces(index, p)"
        :searched="searched"
        :in-plan="plan.copies"
        :note="
          p.id === plan.id ? 'Open' : `${p.unit_ids.length} ${plural(p.unit_ids.length, 'unit')}`
        "
        :aria-current="markedId === p.id"
        @open="emit('open', p.id)"
      >
        <Glyph name="star" class="star" />
      </CompRow>
      <RankedComp
        v-for="c in top.comps"
        :key="c.id"
        :index="index"
        :comp="c"
        sort="avg_place"
        :par="par"
        :searched="searched"
        :in-plan="plan.copies"
        :overview="overview"
        :aria-current="markedId === c.id || previewed === c.id"
        @preview="emit('preview', c)"
        @open="emit('openComp', c)"
      />
    </template>
    <template v-if="team">
      <SectionHead :title="`${team.name} items`" />
      <div v-for="[id, on] in team.holders" :key="id" class="holder">
        <Face :id="id" :index="index" />
        <span class="name">{{ index.nameOf(id) }}</span>
        <ItemRow :index="index" :items="on" />
      </div>
    </template>
    <template v-for="t in traits" :key="t.id">
      <SectionHead :title="t.name" />
      <RosterGrid
        class="members"
        :index="index"
        :plan="plan"
        :units="index.membersOf(t.id)"
        @add="actions.addUnit"
        @remove="actions.removeCopy"
        @ask="ask"
      />
    </template>
    <template v-if="slams.length">
      <SectionHead title="Makes" />
      <ItemGrid
        :index="index"
        :rows="slams"
        :compares="known.size > 0"
        @pick="pick"
        @let-go="letGo"
      />
    </template>
    <ChampionLists :index="index" :plan="plan" :finder="finder" :actions="actions" brief />
    <template v-for="u in its" :key="u.id">
      <SectionHead :title="u.title">
        <button class="all" @click="emit('go', 'items')">All ›</button>
      </SectionHead>
      <BuildRow v-for="(r, i) in u.rows" :key="i" :index="index" :build="r" :own="held" />
      <ItemGrid
        v-if="u.best.length"
        :index="index"
        :rows="u.best"
        compares
        @pick="pick"
        @let-go="letGo"
      />
    </template>
    <template v-for="g in special" :key="g.title">
      <SectionHead :title="g.title">
        <button class="all" @click="emit('go', 'items')">All ›</button>
      </SectionHead>
      <ItemGrid :index="index" :rows="g.rows" compares @pick="pick" @let-go="letGo" />
    </template>
    <template v-if="emblems.length">
      <SectionHead title="Emblems" />
      <div class="cells" @pointerleave="emit('light', null)">
        <button
          v-for="e in emblems"
          :key="e.id"
          :class="{ thin: e.games < THIN }"
          :title="`${index.nameOf(e.id)} · ${fmtCount(e.games)} games`"
          :aria-label="`Add one ${index.nameOf(e.id)}`"
          @pointerenter="
            emit('light', e.trait);
            tips.enter(
              { kind: 'trait', id: e.trait, emblem: e.id },
              $event.currentTarget as Element
            );
          "
          @pointerleave="tips.leave()"
          @click="
            $event.ctrlKey || $event.metaKey
              ? toggle(itemTerm(index, e.id))
              : actions.adjustEmblem(e.trait, true)
          "
          @contextmenu.prevent="actions.adjustEmblem(e.trait, false)"
        >
          <Face :id="e.id" :index="index" />
          <b :class="tone(e.delta)">{{ fmtDelta(e.delta) }}</b>
        </button>
      </div>
    </template>
  </div>
</template>

<style scoped>
  .all {
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 600;
  }
  .all:hover {
    color: var(--text);
  }
  .star {
    width: 17px;
    height: 17px;
    color: var(--accent);
  }
  .holder {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 38px;
    padding: 0 4px;
    border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: var(--fs-small);
    font-weight: 600;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .members {
    padding-top: 6px;
  }
  .cells {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
    padding-top: 8px;
  }
  .cells button {
    display: flex;
    align-items: center;
    gap: 6px;
    justify-content: center;
    height: 38px;
    padding: 0;
    background: var(--raised);
    border-color: var(--line);
  }
  .changes .face {
    width: 24px;
    height: 24px;
  }
  .nth {
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 600;
  }
  .thin {
    opacity: 0.6;
  }
</style>
