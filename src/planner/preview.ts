// A ranked comp tried on the board: at one of the levels it's played at, with the player's picks of
// what changes it (crates/link/src/boards/comp). It never touches a plan until it's opened as one.
import { computed, ref, shallowRef, watch, type Ref } from 'vue';
import type { PlannerBridge } from './bridge';
import type { CatalogIndex } from './catalog';
import { compAsk, NO_PICKS, useOpenComp, type CompBoard, type EmblemFilter } from './comp';
import type { ListedComp } from './compList';
import { byCarries } from './stats';
import type { CompAsk, CompView, LevelGrid, OverviewPack } from './statsTypes';
import type { PlanUnit } from './types';

export interface PreviewOptions {
  index: Readonly<Ref<CatalogIndex | null>>;
  bridge: Pick<PlannerBridge, 'openComp' | 'arrange'>;
  pack: Readonly<Ref<OverviewPack | null>>;
  /** Which of its boards count (compList.ts). */
  emblems: Readonly<Ref<EmblemFilter | null>>;
}

/** The team on the board: who holds what, and who is there because of a pick. */
interface Team {
  unit_ids: string[];
  items: ReadonlyMap<string, readonly string[]>;
  added: ReadonlySet<string>;
}

const teamOf = (view: CompView): Team => ({
  unit_ids: view.board.map((u) => u.unit_id),
  items: new Map(view.board.map((u) => [u.unit_id, u.item_ids])),
  added: new Set(view.board.flatMap((u) => (u.new ? [u.unit_id] : []))),
});

/** The traits its emblems add to. */
const emblemTraits = (index: CatalogIndex, team: Team): string[] =>
  [...team.items.values()].flat().flatMap((id) => index.item(id)?.grants_trait ?? []);

export type Preview = ReturnType<typeof usePreview>;

export function usePreview({ index, bridge, pack, emblems }: PreviewOptions) {
  const comp = shallowRef<ListedComp | null>(null);
  /** One of `levels`; null for the board the list showed. */
  const level = ref<number | null>(null);
  const picks = ref(NO_PICKS);

  const known = computed(() => pack.value?.comps.find((c) => c.key === comp.value?.key));
  /** The levels it has a board for. */
  const levels = computed(() => known.value?.lineups.map((l) => l.level) ?? []);
  const lineup = computed(() => {
    const at = known.value?.lineups.find((l) => l.level === level.value);
    if (!at || !known.value || !index.value) return comp.value?.unit_ids ?? [];
    return byCarries(index.value, at.unit_ids, known.value.carries);
  });

  const boards = () => pack.value?.explorer_boards ?? null;
  const ask = (): CompAsk =>
    compAsk(comp.value?.key ?? '', lineup.value, emblems.value ?? 'any', picks.value);
  const { result, error, busy, retry } = useOpenComp(
    bridge,
    ask,
    boards,
    computed(() => !!comp.value && !!boards())
  );
  /** Rust's answer, once it's for the lineup that's up; an older one's picks may still stand. */
  const view = computed<CompView | null>(() => {
    const got = result.value;
    const same = got && got.key === comp.value?.key && got.lineup.join() === lineup.value.join();
    return same ? got.view : null;
  });
  /** How the comp's games went by level and its carry's star, whichever lineup is up: at its best
   * two stars, which are the ones to choose between. */
  const grid = computed<LevelGrid | null>(() => {
    const got = result.value;
    if (!got || got.key !== comp.value?.key) return null;
    return { ...got.view.levels, stars: got.view.levels.stars.slice(0, 2) };
  });
  const team = computed<Team>(() => {
    if (view.value) return teamOf(view.value);
    const on = new Set(lineup.value);
    const items = [...(comp.value?.items ?? [])].filter(([id]) => on.has(id));
    return { unit_ids: lineup.value, items: new Map(items), added: new Set() };
  });

  /** Where they stand, once Rust has placed them. */
  const units = shallowRef<PlanUnit[]>([]);
  watch(
    () => (comp.value ? team.value.unit_ids : []),
    async (ids, _, onCleanup) => {
      let current = true;
      onCleanup(() => (current = false));
      const [hexes] = ids.length ? await bridge.arrange([ids]) : [[]];
      if (current) units.value = ids.map((unit_id, i) => ({ unit_id, hex: hexes[i] }));
    }
  );

  function show(next: ListedComp | null) {
    comp.value = next;
    level.value = null;
    picks.value = NO_PICKS;
  }

  return {
    comp,
    levels,
    /** The level that's up, when its board is one of the pack's. */
    level: computed(
      () =>
        known.value?.lineups.find(
          (l) => [...l.unit_ids].sort().join() === [...lineup.value].sort().join()
        )?.level ?? null
    ),
    pickLevel(to: number) {
      level.value = to;
      picks.value = NO_PICKS;
    },
    picks,
    view,
    grid,
    error,
    busy,
    retry,
    units,
    team,
    bonus: computed(() => (index.value ? emblemTraits(index.value, team.value) : [])),
    show,
    /** Back to the plan; false when nothing is up. */
    close(): boolean {
      const was = !!comp.value;
      show(null);
      return was;
    },
    /** What opening it as a plan makes: with the picks as they are now, even while the board shown
     * is still catching up. */
    async board(): Promise<CompBoard | null> {
      const idx = index.value;
      if (!idx || !comp.value) return null;
      const caughtUp = !busy.value || !boards();
      const now = caughtUp
        ? team.value
        : await bridge.openComp(ask()).then(teamOf, () => team.value);
      return { unit_ids: now.unit_ids, bonus_traits: emblemTraits(idx, now) };
    },
  };
}
