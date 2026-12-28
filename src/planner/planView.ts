// What the screen shows of the active plan: the plan itself and everything counted from it.
import type { CatalogIndex } from './catalog';
import type { GameText } from './gamedata';
import { activeTraits, tallyTraits, type TraitTally } from './tally';
import type { Plan, PlanState } from './types';

export interface PlanView extends Plan {
  /** Every trait it has, as the game lists them, and the same by trait id. */
  tallies: TraitTally[];
  byTrait: ReadonlyMap<string, TraitTally>;
  /** How many copies of each champion it has. */
  copies: ReadonlyMap<string, number>;
  /** The team size it needs, as the game counts it: Baron Nashor takes two slots. */
  teamSize: number;
  /** Its active traits, unique ones left out. */
  activeTraits: number;
  /** The plan the highlights are on, by name, when it isn't this one. */
  followed: string | null;
  canUndo: boolean;
  hasCode: boolean;
}

export function viewPlan(index: CatalogIndex, state: PlanState, text: GameText | null): PlanView {
  const { active } = state;
  const tallies = tallyTraits(
    index,
    active.units,
    active.bonus_traits,
    (id, count) => text?.styleAt(id, count) ?? null
  );
  const copies = new Map<string, number>();
  for (const { unit_id } of active.units) copies.set(unit_id, (copies.get(unit_id) ?? 0) + 1);
  const followed = state.saved.find((p) => p.id === state.followed_id);
  return {
    ...active,
    tallies,
    byTrait: new Map(tallies.map((t) => [t.trait.id, t])),
    copies,
    teamSize: active.units.reduce((n, u) => n + index.slots(u.unit_id), 0),
    activeTraits: activeTraits(tallies),
    followed: followed && followed.id !== active.id ? followed.name : null,
    canUndo: state.can_undo,
    hasCode: state.team_code.kind === 'ok',
  };
}
