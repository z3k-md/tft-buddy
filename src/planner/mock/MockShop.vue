<script setup lang="ts">
  // The shop marks, the plan strip and the Collab badge over a stand-in shop row, fed from the
  // shared fixtures.
  import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue';
  import finishes from '../../../crates/link/tests/fixtures/stats_finishes.json';
  import statsPack from '../../../crates/link/tests/fixtures/stats.json';
  import strips from '../../../crates/planner/tests/fixtures/plan_strips.json';
  import scenarios from '../../../crates/planner/tests/fixtures/shop_scenarios.json';
  import CollabBadgeView from '../../collab/CollabBadge.vue';
  import CollabCardView from '../../collab/CollabCard.vue';
  import type {
    CollabBadge,
    CollabCard,
    FlagColor,
    Late,
    PlanStrip,
    SentMarks,
  } from '../../contract';
  import ShopMarksView from '../../overlay/ShopMarks.vue';
  import PlanStripView from '../../strip/PlanStrip.vue';
  import { costVar } from '../../ui/colours';
  import { byCostThenName, type CatalogIndex } from '../catalog';

  const props = defineProps<{ index: CatalogIndex }>();
  const params = new URLSearchParams(location.search);

  const scenario = ref(scenarios[1].name);
  const step = ref(0);
  const live = ref(true);
  /** Two boards lit: the cards in turn are in the first, in both and in the second. */
  const two = ref(params.has('two'));
  const strip = computed(() => {
    const name = two.value ? 'two_lit' : 'some_missing';
    return strips.find((s) => s.name === name)!.value as PlanStrip;
  });
  /** Its window's at scale 1. */
  const stripHeight = computed(() => strip.value.rows.length * 110 - 4);
  const TURNS: FlagColor[][] = [['green'], ['green', 'blue'], ['blue']];
  const current = computed(() => scenarios.find((c) => c.name === scenario.value)!);
  const frame = computed(() => current.value.value.steps[step.value].frame);
  /** The fixture's expected marks, kept fresh while the feed is live (as the shop thread does). */
  const marks = shallowRef<SentMarks | null>(null);
  function feed() {
    const steps = current.value.value.steps;
    let expect: SentMarks | null = null;
    for (let i = step.value; i >= 0 && !expect; i--) expect = steps[i].expect as SentMarks | null;
    const shown = expect?.marks.map((m, i) => (two.value ? { ...m, flags: TURNS[i % 3] } : m));
    marks.value = shown ? { marks: shown, expires_ms: Date.now() + 250 } : null;
  }
  let feedTimer = 0;
  onMounted(() => {
    feed();
    feedTimer = window.setInterval(() => live.value && feed(), 120);
  });
  onBeforeUnmount(() => clearInterval(feedTimer));
  function choose(name: string) {
    scenario.value = name;
    step.value = 0;
    feed();
  }
  const [group] = statsPack.collab;
  /** The group's first, the cheapest first, as Rust sends them. */
  const badgeUnits = (ids: string[]) =>
    ids
      .map((id) => props.index.unit(id)!)
      .map((u) => ({
        unit_id: u.id,
        name: u.name,
        cost: u.cost,
        grouped: group.unit_ids.includes(u.id),
      }))
      .sort((a, b) => Number(b.grouped) - Number(a.grouped) || byCostThenName(a, b));
  const shares = (places: number[]) => {
    const all = places.reduce((sum, n) => sum + n, 0);
    return places.map((n) => n / all) as Late['collab'];
  };
  /** The Collab badge at its first spot (src-tauri/src/windows/collab_badge.rs), its card open under the pointer. */
  const collab: CollabBadge = {
    trait_id: 'DA_Collab19',
    units: badgeUnits([...group.unit_ids, 'DA_Sona19']),
    late: { collab: shares(group.late.collab), others: shares(group.late.others) },
    finishes: finishes
      .find((f) => f.unit_ids.join() === group.unit_ids.join())!
      .finishes.slice(0, 3)
      .map((f) => ({ units: badgeUnits(f.unit_ids), top2: f.top2 })),
  };
  const w = 112 / 3440;
  const h = 46 / 1440;
  const collabCard: CollabCard = {
    badge: collab,
    x: 0.5 + 657 / 3440 - w / 2,
    y: 1144 / 1440 - h / 2,
    w,
    h,
  };
  const collabOpen = ref(params.has('collab'));
  function cardUnit(i: number) {
    const slot = frame.value.slots[i];
    return slot.candidate_ids.length ? props.index.unit(slot.candidate_ids[0]) : undefined;
  }
</script>

<template>
  <div class="stage">
    <div class="mock-controls">
      <button
        v-for="c in scenarios"
        :key="c.name"
        :class="{ on: scenario === c.name }"
        :title="c.note"
        @click="choose(c.name)"
      >
        {{ c.name.replace(/_/g, ' ') }}
      </button>
      <span class="sep" />
      <button
        v-for="(_, i) in current.value.steps"
        :key="i"
        :class="{ on: step === i }"
        @click="((step = i), feed())"
      >
        step {{ i + 1 }}
      </button>
      <label class="live"><input v-model="live" type="checkbox" /> live feed</label>
      <label class="live"><input v-model="two" type="checkbox" /> two boards</label>
    </div>
    <p class="note">{{ current.note }}</p>
    <div class="screen">
      <div
        v-for="(slot, i) in frame.slots"
        :key="i"
        class="card"
        :class="slot.kind"
        :style="{
          left: `${slot.rect.x * 100}%`,
          top: `${slot.rect.y * 100}%`,
          width: `${slot.rect.w * 100}%`,
          height: `${slot.rect.h * 100}%`,
          '--c': costVar(cardUnit(i)?.cost ?? 1),
        }"
      >
        <template v-if="cardUnit(i) && frame.visible">
          <img :src="cardUnit(i)!.icon ?? ''" alt="" />
          <span class="card-name"
            >{{ cardUnit(i)!.base_name }}<b>{{ cardUnit(i)!.cost }}</b></span
          >
        </template>
      </div>
      <ShopMarksView :marks="marks" />
      <div class="plan-strip" :style="{ height: `${((0.7 * stripHeight) / 1440) * 100}%` }">
        <PlanStripView :strip="strip" />
      </div>
      <div
        class="collab-badge"
        :style="{
          left: `${collabCard.x * 100}%`,
          top: `${collabCard.y * 100}%`,
          width: `${w * 100}%`,
          height: `${h * 100}%`,
        }"
        @pointerenter="collabOpen = true"
        @pointerleave="collabOpen = false"
      >
        <CollabBadgeView :badge="collab" />
      </div>
      <CollabCardView :card="collabOpen ? collabCard : null" />
    </div>
  </div>
</template>

<style scoped>
  .stage {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 14px;
    overflow: hidden;
  }

  .sep {
    width: 1px;
    height: 18px;
    margin: 0 6px;
    background: #222a35;
  }

  .live {
    display: flex;
    align-items: center;
    gap: 5px;
    margin-left: 8px;
    font-size: 12px;
    color: var(--muted);
  }

  .note {
    margin: 0;
    font-size: 12px;
    color: var(--muted);
  }

  /* The plan strip's window at its first spot (src-tauri/src/windows/strip.rs), and as long as what's
     in it. */
  .plan-strip {
    position: absolute;
    left: 0.5%;
    bottom: 0.8%;
    width: 100%;
  }

  .plan-strip :deep(.row) {
    width: max-content;
  }

  .collab-badge {
    position: absolute;
  }

  /* The game window at 3440×1440, scaled to fit. */
  .screen {
    position: relative;
    width: min(100%, calc((100vh - 140px) * 3440 / 1440));
    aspect-ratio: 3440 / 1440;
    border-radius: 2px;
    overflow: hidden;
    background:
      linear-gradient(180deg, transparent 80%, rgba(0, 0, 0, 0.55) 84%),
      radial-gradient(ellipse at 50% 35%, #3a4f45, #1c2623 70%);
  }

  .card {
    position: absolute;
    overflow: hidden;
    border-radius: 2px;
    background: #12161b;
  }

  .card img {
    width: 100%;
    height: 78%;
    object-fit: cover;
    object-position: 50% 25%;
    display: block;
  }

  .card-name {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 22%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 6%;
    background: linear-gradient(90deg, color-mix(in srgb, var(--c) 55%, #000), #0b0e12);
    font-size: clamp(8px, 1vw, 14px);
    font-weight: 600;
  }
</style>
