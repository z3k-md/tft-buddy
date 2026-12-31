<script setup lang="ts">
  // The Traits tab: the set's traits with the plan's counts, or with something searched the
  // breakpoints side by side, then the traits those games had. A click searches for one.
  import { computed } from 'vue';
  import Average from '../parts/Average.vue';
  import type { CatalogIndex } from '../catalog';
  import CollabBar from './CollabBar.vue';
  import Delta from '../parts/Delta.vue';
  import type { Finder } from './finder';
  import type { PlanView } from '../planView';
  import SectionHead from '../../ui/SectionHead.vue';
  import type { Shown } from './shown';
  import { fmtCount, fmtShare } from '../../ui/numbers';
  import TraitHex from '../parts/TraitHex.vue';
  import TraitList from './TraitList.vue';
  import type { CollabStatus } from '../../contract';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    finder: Shown<Finder>;
    collab: CollabStatus | null;
    styleAt: (traitId: string, count: number) => number | null;
  }>();
  const emit = defineEmits<{
    light: [traitId: string | null];
    pickCollab: [group: number | null];
  }>();
  const { question, answer, ranked, toggle, traitTerm } = props.finder;

  const explored = computed(() => answer.value?.explored);
  const pinned = computed(() => question.value.findLast((t) => t.kind === 'trait')?.id ?? null);
  function pick(id: string) {
    const term = traitTerm(id, props.plan.byTrait.get(id)?.count ?? 0);
    if (term) toggle(term);
  }
  const search = (id: string, count: number) => toggle({ kind: 'trait', id, count });
</script>

<template>
  <div v-if="!question.length || !ranked">
    <CollabBar v-if="collab" :status="collab" :index="index" @pick="(g) => emit('pickCollab', g)" />
    <TraitList
      :index="index"
      :tallies="plan.tallies"
      :pinned="pinned"
      @hover="(id) => emit('light', id)"
      @pin="pick"
    />
  </div>
  <div v-else-if="explored">
    <template v-for="d in explored.depths" :key="d.trait_id">
      <SectionHead :title="index.trait(d.trait_id)?.name ?? d.trait_id" />
      <div class="depths">
        <button
          v-for="s in d.steps"
          :key="s.count"
          class="depth"
          :aria-pressed="s.count === d.picked"
          :title="`${fmtCount(s.boards)} games`"
          @click="search(d.trait_id, s.count)"
        >
          <TraitHex :id="d.trait_id" :index="index" :count="s.count" :style-at="styleAt" />
          <Average :of="s.average" />
        </button>
      </div>
    </template>
    <SectionHead v-if="explored.traits.length" title="Goes with" />
    <button
      v-for="t in explored.traits"
      :key="`${t.trait_id} ${t.count}`"
      class="row"
      :title="`${fmtCount(t.boards)} games`"
      @click="search(t.trait_id, t.count)"
    >
      <TraitHex :id="t.trait_id" :index="index" :count="t.count" :style-at="styleAt" />
      <span class="name">{{ index.trait(t.trait_id)?.name }}</span>
      <Delta :of="t.average" :than="explored.average" />
      <span class="share">{{ fmtShare(t.boards / Math.max(1, explored.boards)) }}</span>
    </button>
  </div>
</template>

<style scoped>
  .depths {
    display: flex;
    gap: 6px;
    padding: 8px 0 4px;
  }
  .depth {
    display: flex;
    flex: 0 1 96px;
    align-items: center;
    justify-content: center;
    gap: 7px;
    min-width: 0;
    height: 36px;
    padding: 0;
    background: var(--raised);
    border: 1px solid var(--line);
  }
  .depth:hover {
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .depth[aria-pressed='true'] {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    border-color: var(--accent);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 34px;
    padding: 0 6px;
    background: none;
    border: 0;
    border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
    text-align: left;
  }
  .row:hover {
    background: var(--hover);
  }
  .name {
    flex: 1;
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .share {
    width: 38px;
    color: var(--muted);
    font-size: var(--fs-caption);
    text-align: right;
  }
</style>
