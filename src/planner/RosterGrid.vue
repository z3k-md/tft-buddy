<script setup lang="ts">
  // Champions as tiles: by cost, by origin or by class (one shows under each of its origins or
  // classes; by trait, every shared trait, when the catalog doesn't tell them apart), or A–Z.
  // Grouped by trait, the sections keep the order they had when the grid appeared: counts change in
  // place as champions are added, and nothing jumps under the pointer.
  import { computed, ref, watch } from 'vue';
  import type { CatalogIndex } from './catalog';
  import type { PlanView } from './planView';
  import { reached, rosterSections, sharedNames, traitOrder, useRosterGroup } from './roster';
  import { nextSteps } from './tally';
  import { tips } from './tips';
  import TraitIcon from './TraitIcon.vue';
  import type { CatalogUnit, Hex, RosterGroup } from './types';
  import UnitTile from './UnitTile.vue';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    /** Just these, in this order; every one in its groups without them. */
    units?: readonly CatalogUnit[];
  }>();
  const emit = defineEmits<{
    add: [id: string, hex: Hex | null];
    remove: [id: string];
    ask: [id: string];
  }>();

  const group = useRosterGroup(() => props.index);
  /** The groupings on offer: Origin and Class when the catalog tells them apart, else Trait. */
  const groups = computed<[RosterGroup, string][]>(() =>
    props.index.hasKinds
      ? [
          ['cost', 'Cost'],
          ['origin', 'Origin'],
          ['class', 'Class'],
          ['name', 'A–Z'],
        ]
      : [
          ['cost', 'Cost'],
          ['trait', 'Trait'],
          ['name', 'A–Z'],
        ]
  );

  const order = ref<string[]>([]);
  watch(
    [group, () => props.plan.id],
    () => (order.value = traitOrder(props.index, props.plan.byTrait)),
    { immediate: true }
  );
  const sections = computed(() =>
    props.units
      ? [{ key: 'all', label: '', units: props.units, cost: undefined, trait: undefined, have: 0 }]
      : rosterSections(props.index, props.index.units, group.value, props.plan.byTrait, order.value)
  );
  const twins = computed(() => sharedNames(props.index.units));
  const steps = computed(() => nextSteps(props.plan.tallies));

  function traitTip(id: string, e: PointerEvent) {
    tips.enter({ kind: 'trait', id }, e.currentTarget as Element);
  }
</script>

<template>
  <div class="roster">
    <div v-if="!units" class="seg" role="tablist" aria-label="Group by">
      <button
        v-for="[g, label] in groups"
        :key="g"
        role="tab"
        :class="{ on: group === g }"
        :aria-selected="group === g"
        @click="group = g"
      >
        {{ label }}
      </button>
    </div>
    <section v-for="sec in sections" :key="sec.key" class="tier">
      <div
        v-if="sec.label"
        class="tier-head"
        :class="{ cost: sec.cost }"
        :aria-label="sec.label"
        @pointerenter="sec.trait && traitTip(sec.trait.id, $event)"
        @pointerleave="sec.trait && tips.leave()"
      >
        <TraitIcon v-if="sec.trait" :id="sec.trait.id" class="tier-icon" :icon="sec.trait.icon" />
        <template v-if="sec.cost">
          <svg class="coin" viewBox="0 0 20 16" width="20" height="16" aria-hidden="true">
            <g transform="rotate(-14 10 8)">
              <path d="M2 6.5v3a8 5 0 0 0 16 0v-3z" fill="#8a7448" />
              <ellipse cx="10" cy="6.5" rx="8" ry="5" fill="#cdb684" />
              <ellipse cx="10" cy="6.5" rx="5" ry="3" fill="none" stroke="#a48c5a" />
            </g>
          </svg>
          <span>{{ sec.cost }}</span>
        </template>
        <span v-else>{{ sec.label }}</span>
        <span v-if="sec.trait" class="tier-bps">
          <template v-for="(b, i) in sec.trait.breakpoints" :key="b">
            <span v-if="i" class="sep">·</span>
            <span :class="{ hit: i === reached(sec.trait, sec.have ?? 0) }">{{ b }}</span>
          </template>
          <b class="tier-have" :class="{ empty: !sec.have }">{{ sec.have || '' }}</b>
        </span>
      </div>
      <div class="grid">
        <UnitTile
          v-for="u in sec.units"
          :key="u.id"
          :index="index"
          :unit="u"
          :name="twins.has(u.base_name) ? u.name : u.base_name"
          :copies="plan.copies.get(u.id) ?? 0"
          :steps="steps"
          @add="(hex) => emit('add', u.id, hex)"
          @remove="emit('remove', u.id)"
          @ask="emit('ask', u.id)"
        />
      </div>
    </section>
  </div>
</template>

<style scoped>
  /* Group toggle */
  .seg {
    display: flex;
    flex: 1;
    gap: 2px;
    padding: 3px;
    border-radius: 2px;
    background: rgba(0, 0, 0, 0.35);
  }

  .seg button {
    flex: 1;
    height: calc(var(--ctl) - 6px);
    border: 0;
    border-radius: 2px;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-small);
    font-weight: 600;
    cursor: pointer;
  }

  .seg button:hover {
    color: var(--text);
  }

  .seg button.on {
    background: rgba(255, 255, 255, 0.09);
    color: var(--text);
  }

  /* Roster grid */
  .tier {
    padding: 4px 2px 10px;
  }

  .tier-head {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 24px;
    margin-bottom: 6px;
    color: var(--muted);
    font-size: var(--fs-small);
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }

  /* A cost section's header: the gold coin and the cost, in plain cream as the game has it. */
  .tier-head.cost {
    gap: 6px;
    color: var(--text);
    font-size: var(--fs-body);
    letter-spacing: 0;
  }

  .coin {
    flex: none;
    width: 20px;
    height: 16px;
  }

  .tier-icon {
    width: 18px;
    height: 18px;
    opacity: 0.85;
  }

  .tier-bps {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 3px;
    font-size: var(--fs-caption);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0;
    color: var(--faint);
  }

  .tier-bps .hit {
    color: var(--accent);
  }

  .tier-bps .sep {
    opacity: 0.5;
  }

  /* Always in its slot, so the breakpoints line up down the list whether or not a section has
     units in the plan. Sized like the tab counts. */
  .tier-have {
    display: inline-grid;
    place-items: center;
    margin-left: 6px;
    width: 22px;
    height: 18px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 16%, transparent);
    color: var(--accent);
    font-size: var(--fs-caption);
    font-weight: 700;
  }

  .tier-have.empty {
    visibility: hidden;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px 8px;
  }
</style>
