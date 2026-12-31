<script setup lang="ts">
  // The strip under the board: the emblems the plan counts, each chip adjusting one copy at a
  // time, what components such a board uses, then, once a unit is on the board, how many units and
  // active traits the plan has. The traits open the routes to Smeech, whom enough of them unlock,
  // and Collab the boards to end on with Sona, whom it unlocks: hers is there once the match's
  // Collab is known, too. With nothing to show it isn't there.
  import { computed } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import type { Under } from './boardView';
  import EmblemCounter from './EmblemCounter.vue';
  import Face from '../parts/Face.vue';
  import { plural } from '../messages';
  import type { PlanView } from '../planView';
  import { SMEECH, TRAITS_NEEDED } from './routes';
  import type { Breakdown } from '../contract/statsTypes';
  import { tips } from '../../ui/tips';
  import type { FinishList } from './useFinishes';
  import type { RouteList } from './useRoutes';
  import { useIcons } from '../../art';

  const props = defineProps<{
    index: CatalogIndex;
    plan: PlanView;
    routes: RouteList;
    finishes: FinishList;
    /** Null while there's nothing to say of the board. */
    breakdown: Breakdown | null;
  }>();
  const emit = defineEmits<{
    adjust: [traitId: string, add: boolean];
  }>();
  const under = defineModel<Under>('under', { required: true });
  const toggle = (list: Under) => (under.value = under.value === list ? 'stats' : list);

  /** More emblems than this show only their art: their names don't fit. */
  const NAMED = 3;

  const icons = useIcons();
  const { active } = props.routes;
  const { available, sona, group, count, needed } = props.finishes;
  const known = computed(() => group.value.length > 0);
  /** One for each emblem the plan counts, all its copies together. */
  const chips = computed(() =>
    props.index.emblems.flatMap((e) => {
      const count = props.plan.byTrait.get(e.trait.id)?.bonus;
      return count ? [{ ...e, count, src: icons.emblem(e.item.id, e.item.icon) }] : [];
    })
  );
</script>

<template>
  <div v-if="chips.length || plan.teamSize || available" class="board-foot">
    <div v-if="chips.length" class="held">
      <span
        v-for="e in chips"
        :key="e.item.id"
        class="held-chip"
        :title="`Counting your ${e.item.name}`"
      >
        <img
          v-if="e.src"
          :src="e.src"
          alt=""
          title=""
          draggable="false"
          @pointerenter="
            tips.enter({ kind: 'item', id: e.item.id }, $event.currentTarget as Element)
          "
          @pointerleave="tips.leave()"
        />
        <span v-if="chips.length <= NAMED || !e.src" class="held-name">{{ e.trait.name }}</span>
        <EmblemCounter
          class="held-count"
          :name="e.item.name"
          :count="e.count"
          @adjust="(add) => emit('adjust', e.trait.id, add)"
        />
      </span>
    </div>
    <div class="uses" title="Components a board uses">
      <span v-for="c in breakdown?.components" :key="c.item_id">
        <Face :id="c.item_id" :index="index" />{{ c.per_board.toFixed(1) }}
      </span>
    </div>
    <div class="totals">
      <span v-if="plan.teamSize" title="Team slots this plan fills">
        <b>{{ plan.teamSize }}</b> {{ plural(plan.teamSize, 'unit') }}
      </span>
      <button
        v-if="sona && available"
        class="unlock"
        :aria-pressed="under === 'finishes'"
        :title="`Boards with ${index.nameOf(sona)}`"
        @click="toggle('finishes')"
      >
        <Face :id="sona" :index="index" />
        <span
          ><b>{{ known ? count : '–' }}</b
          >/{{ needed }} Collab</span
        >
      </button>
      <button
        v-if="plan.teamSize && index.unit(SMEECH)"
        class="unlock"
        :aria-pressed="under === 'routes'"
        title="Routes to Smeech"
        @click="toggle('routes')"
      >
        <Face :id="SMEECH" :index="index" />
        <span
          ><b>{{ active }}</b
          >/{{ TRAITS_NEEDED }} traits</span
        >
      </button>
      <span v-else-if="plan.teamSize" title="Active traits, not counting unique ones">
        <b>{{ plan.activeTraits }}</b> {{ plural(plan.activeTraits, 'trait') }}
      </span>
    </div>
  </div>
</template>

<style scoped>
  .board-foot {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 40px;
    margin-top: 10px;
    padding: 0 10px;
    border: 1px solid var(--line);
    background: rgba(4, 7, 11, 0.35);
  }

  .held {
    flex: 0 1 auto;
    display: flex;
    gap: 6px;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }

  /* Wide enough for the art and the count: a long name gives way first, then the row scrolls. */
  .held-chip {
    flex: 0 1 auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 84px;
    height: 28px;
    padding: 0 2px 0 4px;
    border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    color: var(--text);
    font-size: var(--fs-caption);
    font-weight: 600;
  }

  .held-chip img {
    flex: none;
    width: 20px;
    height: 20px;
    object-fit: contain;
  }

  .held-name {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .held-count {
    flex: none;
    margin-left: auto;
  }

  /* The most used first; those there's no room for wrap out of sight. */
  .uses {
    flex: 1 1 0;
    display: flex;
    flex-wrap: wrap;
    gap: 0 12px;
    min-width: 0;
    height: 24px;
    overflow: hidden;
    color: var(--muted);
    font-size: var(--fs-caption);
    font-variant-numeric: tabular-nums;
  }

  .uses span {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 24px;
  }

  .uses .face {
    width: 22px;
    height: 22px;
    border-width: 1px;
  }

  /* The plan's two totals, the largest figures on the board. */
  .totals {
    flex: none;
    display: flex;
    align-items: center;
    gap: 16px;
    color: var(--muted);
    font-size: var(--fs-small);
    white-space: nowrap;
  }

  .totals b {
    color: var(--text);
    font-size: 22px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    line-height: 1;
  }

  .unlock {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 32px;
    padding: 0 8px 0 4px;
    border-color: var(--gold-line);
    background: none;
    color: inherit;
    font-size: inherit;
  }

  .unlock:last-child {
    margin-right: -6px;
  }

  .unlock + .unlock {
    margin-left: -8px;
  }

  .unlock:hover,
  .unlock[aria-pressed='true'] {
    border-color: var(--accent);
    background: var(--accent-dim);
  }

  .unlock .face {
    width: 24px;
    height: 24px;
    pointer-events: none;
  }
</style>
