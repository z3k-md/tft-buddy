<script setup lang="ts">
  // The strip under the board: the emblems the plan counts, each chip adjusting one copy at a time
  // and the last counting those there's no room for, what components such a board uses, then, once a
  // unit is on the board, how many units and active traits the plan has. The traits open the routes
  // to Smeech, whom enough of them unlock, and Collab the boards to end on with Sona, whom it
  // unlocks: hers is there once the match's Collab is known, too. With nothing to show it isn't
  // there.
  import { computed, ref } from 'vue';
  import type { CatalogIndex } from '../catalog';
  import type { Under } from './boardView';
  import { CHIP, CHIP_GAP, chipsIn, MORE } from './emblemChips';
  import Face from '../parts/Face.vue';
  import { plural } from '../../ui/numbers';
  import type { PlanView } from '../planView';
  import { SMEECH, TRAITS_NEEDED } from './routes';
  import Stepper from './Stepper.vue';
  import type { Breakdown } from '../../contract';
  import { tips } from '../tips/tips';
  import type { FinishList } from './useFinishes';
  import type { RouteList } from './useRoutes';
  import { useWidth } from './useWidth';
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

  /** More emblems than this show only their art, as do fewer with some left out: their names don't
   * fit. */
  const NAMED = 3;

  const icons = useIcons();
  const { active } = props.routes;
  const { available, sona, known, count, needed } = props.finishes;
  /** One for each emblem the plan counts, all its copies together. */
  const chips = computed(() =>
    props.index.emblems.flatMap((e) => {
      const count = props.plan.byTrait.get(e.trait.id)?.bonus;
      return count ? [{ ...e, count, src: icons.emblem(e.item.id, e.item.icon) }] : [];
    })
  );
  const counts = ref<HTMLElement | null>(null);
  const width = useWidth(counts, Infinity);
  const shown = computed(() => chips.value.slice(0, chipsIn(width.value, chips.value.length)));
  const rest = computed(() => chips.value.slice(shown.value.length));
  const named = computed(() => chips.value.length <= NAMED && !rest.value.length);
  const names = computed(() =>
    rest.value.map((e) => e.trait.name + (e.count > 1 ? ` ×${e.count}` : '')).join(', ')
  );
</script>

<template>
  <div v-if="chips.length || plan.teamSize || available" class="board-foot">
    <div ref="counts" class="counts">
      <div v-if="chips.length" class="held">
        <span
          v-for="e in shown"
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
          <span v-if="named || !e.src" class="held-name">{{ e.trait.name }}</span>
          <Stepper
            class="held-count"
            :name="e.item.name"
            :count="e.count"
            @adjust="(add) => emit('adjust', e.trait.id, add)"
          />
        </span>
        <span
          v-if="rest.length"
          class="held-chip more"
          :aria-label="`And ${names}`"
          v-on="tips.label(names)"
          >+{{ rest.length }}</span
        >
      </div>
      <div class="uses" title="Components a board uses">
        <span v-for="c in breakdown?.components" :key="c.item_id">
          <Face :id="c.item_id" :index="index" />{{ c.per_board.toFixed(1) }}
        </span>
      </div>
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

  /* As wide as the totals leave it, whatever is in it: its width says how many chips that is. */
  .counts {
    flex: 1 1 0;
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .held {
    flex: 0 1 auto;
    display: flex;
    gap: v-bind('`${CHIP_GAP}px`');
    min-width: 0;
  }

  /* A long name gives way first. */
  .held-chip {
    flex: 0 1 auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: v-bind('`${CHIP}px`');
    height: 28px;
    padding: 0 2px 0 4px;
    border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    color: var(--text);
    font-size: var(--fs-caption);
    font-weight: 600;
  }

  .more {
    flex: none;
    justify-content: center;
    width: v-bind('`${MORE}px`');
    min-width: 0;
    padding: 0;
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
