<script setup lang="ts">
  // The planner in a plain browser (`bun run vite`, then http://localhost:1430/): PlannerView over
  // the mock bridge, as the panel drawn over a stand-in game, and the shop marks, plan strip and
  // Collab badge over a stand-in shop row, fed from the shared fixtures. Dev builds only.
  import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue';
  import pack from '../../../data/setpack.json';
  import scenarios from '../../../crates/planner/tests/fixtures/shop_scenarios.json';
  import PlannerView from '../PlannerView.vue';
  import type { Sample } from '../../api';
  import { DESIGN_H } from '../../panel/design';
  import SampleMenu from '../../panel/SampleMenu.vue';
  import finishes from '../../../crates/link/tests/fixtures/stats_finishes.json';
  import statsPack from '../../../crates/link/tests/fixtures/stats.json';
  import strips from '../../../crates/planner/tests/fixtures/plan_strips.json';
  import CollabBadgeView from '../../collab/CollabBadge.vue';
  import CollabCardView from '../../collab/CollabCard.vue';
  import type { CollabBadge, CollabCard } from '../../collab/types';
  import PlanStripView from '../../strip/PlanStrip.vue';
  import ShopMarksView from '../../overlay/ShopMarks.vue';
  import type { PlannerBridge } from '../contract/bridge';
  import { byCostThenName, CatalogIndex, costVar } from '../catalog';
  import { createMarksSwitch } from '../../marks';
  import { createMockBridge } from './mock';
  import { catalogFromSetpack, type SetPackJson } from './setpack';
  import { useStats } from '../stats';
  import type {
    Case,
    FlagColor,
    PlanStrip,
    ShopFrame,
    ShopMarks,
    ShopScenario,
  } from '../contract/types';

  type View = 'panel' | 'marks';
  const params = new URLSearchParams(location.search);
  const view = ref<View>((params.get('layout') as View) || 'panel');
  const panelOpen = ref(true);

  // The mock, with close() hiding the panel and Ctrl+H showing it, as the shell does.
  const mock = createMockBridge();
  const opened = new Set<() => void>();
  const bridge: PlannerBridge = {
    ...mock,
    close: async () => {
      panelOpen.value = false;
    },
    onOpened: async (cb) => {
      opened.add(cb);
      return () => opened.delete(cb);
    },
  };
  const stats = useStats(bridge);
  const sample = ref<Sample>({ by: 'player', rank: 'emerald', regions: ['na', 'euw', 'kr'] });
  const highlights = createMarksSwitch(async (on) => on);
  const highlighting = highlights.on;
  function onKey(e: KeyboardEvent) {
    if (e.ctrlKey && !e.shiftKey && !e.altKey && e.code === 'KeyH') {
      e.preventDefault();
      panelOpen.value = !panelOpen.value;
      if (panelOpen.value) requestAnimationFrame(() => opened.forEach((cb) => cb()));
    }
  }
  onMounted(() => window.addEventListener('keydown', onKey));
  onBeforeUnmount(() => window.removeEventListener('keydown', onKey));

  // ---- Shop marks demo ------------------------------------------------------------------------

  /** The strip's fixture, and its window's size at scale 1 (src-tauri/src/windows/strip.rs). */
  const strip = computed(() => strips[two.value ? 2 : 1].value as PlanStrip);
  const stripSize = computed(() => {
    const { rows } = strip.value;
    const tiles = Math.max(...rows.map((r) => r.units.length));
    return { w: tiles * 89 + (rows[0].flag ? 56 : 0) + 17, h: rows.length * 110 - 4 };
  });

  const index = new CatalogIndex(catalogFromSetpack(pack as SetPackJson));
  const cases = scenarios as Case<ShopScenario>[];
  const scenario = ref(cases[1].name);
  const step = ref(0);
  const live = ref(true);
  /** Two boards lit: the cards in turn are in the first, in both and in the second. */
  const two = ref(params.has('two'));
  const TURNS: FlagColor[][] = [['green'], ['green', 'blue'], ['blue']];
  const current = computed(() => cases.find((c) => c.name === scenario.value)!);
  const frame = computed<ShopFrame>(() => current.value.value.steps[step.value].frame);
  /** The fixture's expected marks, kept fresh while the feed is live (as the shop thread does). */
  const marks = shallowRef<ShopMarks | null>(null);
  function feed() {
    const steps = current.value.value.steps;
    let expect: ShopMarks | null = null;
    for (let i = step.value; i >= 0 && !expect; i--) expect = steps[i].expect;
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
      .map((id) => index.unit(id)!)
      .map((u) => ({
        unit_id: u.id,
        name: u.name,
        cost: u.cost,
        grouped: group.unit_ids.includes(u.id),
      }))
      .sort((a, b) => Number(b.grouped) - Number(a.grouped) || byCostThenName(a, b));
  const shares = (places: number[]) => {
    const all = places.reduce((sum, n) => sum + n, 0);
    return places.map((n) => n / all);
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
    return slot.candidate_ids.length ? index.unit(slot.candidate_ids[0]) : undefined;
  }
  // The panel window's 1240×800, with the page zoomed into it as PanelView does.
  const panelFit = {
    zoom: String(800 / DESIGN_H),
    width: `${(1240 * DESIGN_H) / 800}px`,
    height: `${DESIGN_H}px`,
  };
</script>

<template>
  <div class="harness">
    <nav class="bar">
      <b>TFT Buddy</b><span class="muted">planner mock</span>
      <div class="seg">
        <button :class="{ on: view === 'panel' }" @click="view = 'panel'">Panel 1240×800</button>
        <button :class="{ on: view === 'marks' }" @click="view = 'marks'">Shop marks</button>
      </div>
      <div v-if="view === 'panel'" class="seg">
        <button :class="{ on: highlighting }" @click="highlights.set(!highlighting)">
          Highlights
        </button>
      </div>
      <span v-if="view === 'panel'" class="muted"
        >Esc closes · <kbd>Ctrl+H</kbd> reopens · paste a team code to import</span
      >
    </nav>

    <div v-if="view === 'panel'" class="stage game">
      <div class="game-hud">
        <div v-for="n in 5" :key="n" class="fake-card" aria-hidden="true" />
      </div>
      <div v-if="panelOpen" class="frame" :style="panelFit">
        <PlannerView :bridge="bridge" :stats="stats" :highlights="highlights">
          <template #sample><SampleMenu :sample="sample" @set="(s) => (sample = s)" /></template>
        </PlannerView>
      </div>
      <div v-else class="closed">Panel closed · <kbd>Ctrl+H</kbd></div>
    </div>

    <div v-else class="stage marks-stage">
      <div class="controls">
        <button
          v-for="c in cases"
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
        <div
          class="plan-strip"
          :style="{
            aspectRatio: `${stripSize.w} / ${stripSize.h}`,
            height: `${((0.7 * stripSize.h) / 1440) * 100}%`,
          }"
        >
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
  </div>
</template>

<style scoped>
  .harness {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: #07090c;
  }

  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 40px;
    padding: 0 14px;
    border-bottom: 1px solid #161b22;
    font-size: 12px;
  }

  .bar b {
    color: var(--accent);
  }

  .seg {
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: 2px;
    background: #10151b;
  }

  .seg button,
  .controls button {
    height: 24px;
    padding: 0 10px;
    border: 0;
    border-radius: 2px;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
  }

  .seg button.on,
  .controls button.on {
    background: #1e2630;
    color: var(--text);
  }

  kbd {
    font-family: inherit;
    padding: 0 4px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.08);
    color: var(--text);
  }

  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }

  /* A stand-in for the game behind the panel. */
  .game {
    background:
      radial-gradient(ellipse at 30% 20%, rgba(80, 120, 170, 0.35), transparent 60%),
      radial-gradient(ellipse at 75% 70%, rgba(150, 90, 60, 0.3), transparent 55%),
      linear-gradient(160deg, #1d2a3a, #2b2620 60%, #191a1d);
  }

  /* The plan strip's window at its first spot (src-tauri/src/windows/strip.rs). */
  .plan-strip {
    position: absolute;
    left: 0.5%;
    bottom: 0.8%;
  }

  .collab-badge {
    position: absolute;
  }

  .game-hud {
    position: absolute;
    left: 50%;
    bottom: 12px;
    transform: translateX(-50%);
    display: flex;
    gap: 8px;
  }

  .fake-card {
    width: 110px;
    height: 80px;
    border-radius: 2px;
    background: linear-gradient(180deg, #3b4a5c, #1b222b);
    opacity: 0.6;
  }

  .frame {
    flex: none;
  }

  .closed {
    color: rgba(255, 255, 255, 0.7);
    font-size: 13px;
  }

  .marks-stage {
    flex-direction: column;
    justify-content: flex-start;
    gap: 10px;
    padding: 14px;
  }

  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }

  .controls .sep {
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
