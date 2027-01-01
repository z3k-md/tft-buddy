<script setup lang="ts">
  // Champions as tiles: every one by cost, or just the ones given. A click puts one on the board, a
  // right-click takes it off, and Ctrl and a click searches for it.
  import { computed, ref } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import type { Finder } from './finder';
  import type { PlanView } from '../planView';
  import { costTiers, sharedNames } from './roster';
  import type { Shown } from './shown';
  import { nextSteps } from '../rules/tally';
  import { unitTerm } from '../rules/terms';
  import type { CatalogUnit } from '../../contract';
  import UnitTile from './UnitTile.vue';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    actions: PlanActions;
    /** Just these, in this order; every one by cost without them. */
    units?: readonly CatalogUnit[];
  }>();
  const { pick } = props.finder;
  const { addUnit, removeCopy } = props.actions;

  const roster = ref<HTMLElement | null>(null);
  const beside = () => roster.value;
  const tiers = computed(() =>
    props.units ? [{ cost: null, units: props.units }] : costTiers(props.index.units)
  );
  const twins = computed(() => sharedNames(props.index.units));
  const steps = computed(() => nextSteps(props.plan.tallies));
</script>

<template>
  <div ref="roster" class="roster">
    <section v-for="tier in tiers" :key="tier.cost ?? 'all'" class="tier">
      <div v-if="tier.cost" class="tier-head" :aria-label="`${tier.cost} cost`">
        <svg class="coin" viewBox="0 0 20 16" width="20" height="16" aria-hidden="true">
          <g transform="rotate(-14 10 8)">
            <path d="M2 6.5v3a8 5 0 0 0 16 0v-3z" fill="#8a7448" />
            <ellipse cx="10" cy="6.5" rx="8" ry="5" fill="#cdb684" />
            <ellipse cx="10" cy="6.5" rx="5" ry="3" fill="none" stroke="#a48c5a" />
          </g>
        </svg>
        <span>{{ tier.cost }}</span>
      </div>
      <div class="grid">
        <UnitTile
          v-for="u in tier.units"
          :key="u.id"
          :index="index"
          :unit="u"
          :name="twins.has(u.base_name) ? u.name : u.base_name"
          :copies="plan.copies.get(u.id) ?? 0"
          :steps="steps"
          :beside="beside"
          @add="(hex) => addUnit(u.id, hex)"
          @remove="removeCopy(u.id)"
          @ask="pick(unitTerm(index, u.id))"
        />
      </div>
    </section>
  </div>
</template>

<style scoped>
  .tier {
    padding: 4px 2px 10px;
  }

  /* The gold coin and the cost, in plain cream as the game has it. */
  .tier-head {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    margin-bottom: 6px;
    color: var(--text);
    font-size: var(--fs-body);
    font-weight: 700;
  }

  .coin {
    flex: none;
    width: 20px;
    height: 16px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px 8px;
  }
</style>
