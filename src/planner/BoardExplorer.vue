<script setup lang="ts">
  // What to play with what you have: the player says which items, components, emblems and
  // champions they hold, and the strongest comps for them stand side by side, each with what its
  // carries build next. The rest are listed below; one of those takes the third card's place.
  import { computed, onActivated, onDeactivated, ref, watch } from 'vue';
  import type { PlannerBridge } from './bridge';
  import type { CatalogIndex } from './catalog';
  import CompCard from './CompCard.vue';
  import { carryRows, fmtShare, letGo, planEmblems, toHolding, useExplorer } from './explorer';
  import Face from './Face.vue';
  import HoldPicker from './HoldPicker.vue';
  import { fmtAvg, fmtCount, fmtDelta, lineupUnits, pickLineup, tone } from './stats';
  import { tips } from './tips';
  import type { Plan, StatsComp, StatsLineup } from './types';

  const props = defineProps<{
    index: CatalogIndex;
    plan: Plan;
    bridge: PlannerBridge;
    /** The stats pack's comps, by key. */
    comps: ReadonlyMap<string, StatsComp>;
    /** Which ranked boards are on this PC; null until they're downloaded. */
    boards: string | null;
    query: string;
  }>();
  const emit = defineEmits<{
    clearSearch: [];
    add: [comp: { name: string }, lineup: StatsLineup];
  }>();

  /** What the player picked; the plan's emblems until they pick, and again on another plan. */
  const picked = ref<string[] | null>(null);
  const held = computed(() => picked.value ?? planEmblems(props.index, props.plan));
  /** The comp put in the third card, by key. */
  const third = ref<string | null>(null);
  watch(
    () => props.plan.id,
    () => {
      picked.value = null;
      third.value = null;
    }
  );
  function change(next: string[]) {
    tips.close();
    picked.value = next;
    emit('clearSearch');
  }
  const hold = (id: string) => change([...held.value, id]);
  const release = (id: string) => held.value.includes(id) && change(letGo(held.value, id));
  const removeAt = (at: number) => change(held.value.filter((_, i) => i !== at));
  /** Finished things by name while there's room. */
  const named = computed(() => {
    const whole = held.value.filter((id) => props.index.item(id)?.kind !== 'component');
    return whole.length <= 4 && held.value.length <= 6;
  });
  const nameOf = (id: string) => props.index.unit(id)?.name ?? props.index.item(id)?.name ?? id;

  const active = ref(true);
  onActivated(() => (active.value = true));
  onDeactivated(() => (active.value = false));
  const { result, error, busy, retry } = useExplorer(
    props.bridge,
    () => toHolding(props.index, held.value),
    () => props.boards,
    active
  );

  const all = computed(() =>
    (result.value?.comps ?? []).map((comp) => {
      const known = props.comps.get(comp.key);
      return {
        comp,
        lineup: comp.lineup ?? (known ? pickLineup(known) : null),
        core: known?.carries ?? comp.carries.map((c) => c.unit_id),
      };
    })
  );
  const cards = computed(() => {
    const swapped = all.value.slice(3).find((c) => c.comp.key === third.value);
    return swapped ? [...all.value.slice(0, 2), swapped] : all.value.slice(0, 3);
  });
  /** The rest, each with its first carry that has an item to build, else its first. */
  const rows = computed(() =>
    all.value
      .filter((c) => !cards.value.includes(c))
      .map((c) => {
        const carries = carryRows(props.index, c.comp, held.value);
        return { ...c, lead: carries.find((x) => x.next.length) ?? carries.at(0) };
      })
  );
  function add({ comp, lineup }: (typeof all.value)[number]) {
    if (lineup) emit('add', { name: comp.name }, lineup);
  }

  // Keys: while searching they move through what is found and Enter holds it; otherwise through
  // the comps, where Enter adds a card's and brings a row's up. Tab turns the picker's tabs.
  const picker = ref<InstanceType<typeof HoldPicker> | null>(null);
  const root = ref<HTMLElement | null>(null);
  const cursor = ref<string | null>(null);
  watch([result, () => props.query], () => (cursor.value = null));
  function move(step: number) {
    if (props.query.trim()) return picker.value?.move(step);
    const keys = [...cards.value, ...rows.value].map((c) => c.comp.key);
    if (!keys.length) return;
    const at = keys.indexOf(cursor.value ?? '');
    cursor.value = keys[at < 0 ? 0 : Math.max(0, Math.min(keys.length - 1, at + step))];
    root.value?.querySelectorAll('.row')[at + step - cards.value.length]?.scrollIntoView({
      block: 'nearest',
    });
  }
  function commit() {
    if (props.query.trim()) return picker.value?.commit();
    const card = cards.value.find((c) => c.comp.key === cursor.value);
    if (card) add(card);
    else if (cursor.value) third.value = cursor.value;
  }
  defineExpose({
    move,
    commit,
    switchList: () => picker.value?.switchTab(),
    dropLast: () => held.value.length && removeAt(held.value.length - 1),
  });
</script>

<template>
  <section ref="root" class="explorer" aria-label="Explorer">
    <div class="holding">
      <h1>Holding</h1>
      <button
        v-for="(id, i) in held"
        :key="i"
        class="chip"
        :aria-label="`Remove ${nameOf(id)}`"
        @click="removeAt(i)"
      >
        <Face :index="index" :id="id" />
        <span v-if="named && index.item(id)?.kind !== 'component'">{{ nameOf(id) }}</span>
        <span class="x" aria-hidden="true">×</span>
      </button>
      <button class="clear" :disabled="!held.length" @click="change([])">Clear</button>
    </div>
    <div class="columns">
      <HoldPicker
        ref="picker"
        :index="index"
        :held="held"
        :query="query"
        @hold="hold"
        @release="release"
      />
      <div v-if="error" class="message" role="alert">
        <b>{{ error }}</b>
        <button @click="retry">Retry</button>
      </div>
      <div v-else-if="result && !all.length" class="message">
        <b>No comp holds all of this</b>
        <button v-for="d in result.drops" :key="d.id" @click="release(d.id)">
          <Face :index="index" :id="d.id" />
          <span>Without {{ nameOf(d.id) }}</span>
          <span class="muted"
            >{{ fmtCount(d.boards) }} {{ d.boards === 1 ? 'board' : 'boards' }}</span
          >
        </button>
      </div>
      <div v-else class="answers" :aria-busy="busy">
        <div class="cards">
          <CompCard
            v-for="c in cards"
            :key="c.comp.key"
            :index="index"
            :comp="c.comp"
            :lineup="c.lineup"
            :core="c.core"
            :held="held"
            :aria-current="cursor === c.comp.key"
            @add="add(c)"
          />
        </div>
        <div v-if="rows.length" class="rows">
          <button
            v-for="c in rows"
            :key="c.comp.key"
            class="row"
            :aria-current="cursor === c.comp.key"
            @click="third = c.comp.key"
          >
            <span class="name">{{ c.comp.name }}</span>
            <span class="faces">
              <Face
                v-for="u in lineupUnits(index, c.lineup?.unit_ids ?? [], c.core)"
                :key="u.id"
                :index="index"
                :id="u.id"
                :class="{ carry: u.carry }"
              />
            </span>
            <span class="faces build">
              <template v-if="c.lead">
                <Face :index="index" :id="c.lead.unit_id" />
                <Face
                  v-for="(item, i) in c.lead.items"
                  :key="i"
                  :index="index"
                  :id="item.id"
                  :class="{ make: item.make }"
                />
              </template>
            </span>
            <span class="faces">
              <template v-for="n in c.lead?.next.slice(0, 1)" :key="n.item_id">
                <span class="muted" aria-hidden="true">→</span>
                <Face :index="index" :id="n.item_id" />
                <b :class="tone(n.delta)">{{ fmtDelta(n.delta) }}</b>
              </template>
            </span>
            <b>{{ fmtAvg(c.comp.expected) }}</b>
            <span class="muted">{{ held.length ? fmtShare(c.comp.fit) : '' }}</span>
          </button>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
  .explorer {
    grid-column: 1/-1;
    grid-row: 2;
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 0 16px 13px;
    font-size: var(--fs-small);
    font-variant-numeric: tabular-nums;
  }
  .holding {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    height: 56px;
  }
  h1 {
    margin: 0 7px 0 0;
    color: var(--gold-bright);
    font-family: var(--display);
    font-size: var(--fs-title);
    font-weight: 700;
    text-transform: uppercase;
  }
  .chip {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    padding: 0 8px 0 4px;
    background: #121a23;
    border-color: var(--gold-line);
    font-weight: 600;
    white-space: nowrap;
  }
  .chip:hover {
    border-color: var(--accent);
    color: var(--gold-bright);
  }
  .x {
    color: var(--accent);
  }
  .clear,
  .message button {
    height: 30px;
    background: transparent;
    border-color: var(--gold-line);
    color: var(--accent);
    font-weight: 600;
  }
  .clear {
    margin-left: auto;
  }
  .columns {
    display: grid;
    flex: 1;
    grid-template-columns: 300px minmax(0, 1fr);
    gap: 12px;
    min-height: 0;
  }
  .answers {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  /* Only an answer that takes a while dims the last one. */
  .answers[aria-busy='true'] {
    opacity: 0.5;
    transition: opacity 0s 0.25s;
  }
  .cards {
    display: grid;
    flex: none;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }
  .card[aria-current='true'] {
    border-color: var(--accent);
  }
  .rows {
    min-height: 0;
    padding: 5px;
    overflow-y: auto;
    scrollbar-width: thin;
    background: rgba(5, 9, 14, 0.45);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 268px 118px 100px 40px 42px;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 38px;
    padding: 0 8px;
    background: none;
    border-color: transparent;
    text-align: right;
  }
  .row:nth-child(odd) {
    background: var(--raised);
  }
  .row:hover,
  .row[aria-current='true'] {
    background: var(--accent-dim);
    border-color: var(--gold-line);
  }
  .name {
    overflow: hidden;
    font-weight: 600;
    text-align: left;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .faces {
    display: flex;
    align-items: center;
    gap: 3px;
    min-width: 0;
  }
  .faces .face {
    flex: 0 1 26px;
    width: 26px;
    height: 26px;
  }
  .build {
    justify-content: flex-end;
  }
  .make {
    border-color: #5ee1bd;
  }
  .carry {
    box-shadow: 0 0 0 1.5px var(--gold-bright);
  }
  .faces b {
    margin-left: 2px;
    font-size: var(--fs-caption);
  }
  .muted {
    color: var(--muted);
    font-size: var(--fs-caption);
  }
  .good {
    color: #5ee1bd;
  }
  .bad {
    color: #fa988d;
  }
  .message {
    display: grid;
    gap: 10px;
    margin: auto;
    justify-items: stretch;
    text-align: center;
  }
  .message b {
    margin-bottom: 6px;
    font-size: var(--fs-title);
  }
  .message button {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 9px;
    height: 40px;
  }
  .message button .muted {
    margin-left: auto;
    padding-left: 18px;
  }
</style>
