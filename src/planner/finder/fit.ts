// What the champion searched would change on the player's board: in for one that's there, or as one
// more. Rust compares the past ranked boards with the rest of it (crates/link/src/boards/fit.rs).
// The board is the planner's, however it was filled: typed, opened from a comp, or a Snapshot
// (docs/compliance.md).
import { computed, onActivated, onDeactivated, ref, type Ref } from 'vue';
import { useAnswers } from '../answers';
import type { PlannerBridge } from '../bridge';
import type { Finder } from './finder';
import type { PlanView } from '../planView';
import type { Shown } from './shown';
import { onlyUnit } from '../terms';
import type { Change, Fit, Levels, OverviewPack } from '../../contract';

/** The most changes shown: one row of them. */
const SHOWN = 3;

interface Question {
  unit_id: string;
  team: string[];
  levels: Levels | null;
}
export interface BoardChange extends Change {
  into: string;
  /** Who leaves; null for one more. */
  out: string | null;
  /** The champions on the board after it. */
  size: number;
}

/** The best few to replace, and joining, which always has a place. */
export function changesOf({ unit_id: into, team }: Question, { joins, replaces }: Fit) {
  const size = team.length;
  const swaps = replaces.slice(0, joins ? SHOWN - 1 : SHOWN);
  const changes: BoardChange[] = swaps.map(({ unit_id: out, delta, games }) => ({
    into,
    out,
    size,
    delta,
    games,
  }));
  if (joins) changes.push({ into, out: null, size: size + 1, ...joins });
  return changes;
}

/** Call in the setup of a tab that's kept while hidden: it asks only while it's up. */
export function useFit(opts: {
  plan: () => PlanView;
  pack: Readonly<Ref<OverviewPack | null>>;
  bridge: Pick<PlannerBridge, 'fit'>;
  finder: Pick<Shown<Finder>, 'question' | 'hit' | 'levels'>;
}) {
  const { question, hit, levels } = opts.finder;
  const up = ref(true);
  onActivated(() => (up.value = true));
  onDeactivated(() => (up.value = false));

  /** For one champion, searched alone, who isn't on the board. */
  const asking = computed((): Question | null => {
    const unit = onlyUnit(question.value);
    if (!unit || question.value.length > 1 || hit.value?.comp) return null;
    const { copies } = opts.plan();
    if (!copies.size || copies.has(unit.id)) return null;
    return { unit_id: unit.id, team: [...copies.keys()].sort(), levels: levels.value };
  });
  const boards = () => opts.pack.value?.explorer_boards ?? null;
  const { result } = useAnswers(
    async (q: Question | null) =>
      q ? changesOf(q, await opts.bridge.fit(q.team, q.unit_id, q.levels)) : [],
    () => asking.value,
    JSON.stringify,
    boards,
    computed(() => up.value && !!asking.value && !!boards())
  );
  /** Best first, joining last. The last ones stay up while the next are worked out. */
  return computed(() => (asking.value && result.value) || []);
}
