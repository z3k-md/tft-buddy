<script setup lang="ts">
  // What the champion searched would change on the player's board (fit.ts), each a click to make.
  import { toRef } from 'vue';
  import type { PlannerBridge } from '../bridge';
  import type { CatalogIndex } from '../catalog';
  import DeltaCell from './DeltaCell.vue';
  import Face from '../parts/Face.vue';
  import type { Finder } from './finder';
  import { useFit, type BoardChange } from './fit';
  import type { PlanView } from '../planView';
  import SectionHead from '../../ui/SectionHead.vue';
  import type { Shown } from './shown';
  import { fmtCount } from '../../ui/numbers';
  import type { OverviewPack } from '../../contract';
  import type { PlanActions } from '../usePlanActions';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    pack: OverviewPack | null;
    actions: PlanActions;
    bridge: PlannerBridge;
  }>();
  const changes = useFit({
    plan: () => props.plan,
    pack: toRef(props, 'pack'),
    bridge: props.bridge,
    finder: props.finder,
  });

  const make = ({ into, out }: BoardChange) =>
    out ? props.actions.replaceUnit(out, into) : props.actions.addUnit(into);
  function label({ into, out, size }: BoardChange) {
    const name = props.index.nameOf(into);
    return out ? `${name} for ${props.index.nameOf(out)}` : `${name} as ${size}th unit`;
  }
</script>

<template>
  <template v-if="changes.length">
    <SectionHead title="On your board" />
    <div class="cells changes">
      <DeltaCell
        v-for="c in changes"
        :key="c.out ?? ''"
        :delta="c.delta"
        :games="c.games"
        :title="`${label(c)} · ${fmtCount(c.games)} games`"
        :aria-label="label(c)"
        @click="make(c)"
      >
        <template v-if="c.out">
          <Face :id="c.out" :index="index" />
          <span class="muted" aria-hidden="true">→</span>
        </template>
        <span v-else class="nth">{{ c.size }}th</span>
        <Face :id="c.into" :index="index" />
      </DeltaCell>
    </div>
  </template>
</template>

<style scoped>
  .cells {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
    padding-top: 8px;
  }
  .cells .face {
    width: 24px;
    height: 24px;
  }
  .nth {
    color: var(--muted);
    font-size: var(--fs-caption);
    font-weight: 600;
  }
</style>
