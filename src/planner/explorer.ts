// What the player says they have, and the comps Rust finds for it. Only what they picked by hand
// and the plan's emblems: no shop, capture or match state.
import type { Ref } from 'vue';
import { useAnswers } from './answers';
import type { PlannerBridge } from './bridge';
import type { CatalogIndex } from './catalog';
import type { Exploration, ExploreComp, Holding } from './statsTypes';
import type { CatalogItem, Plan } from './types';

// crates/link/src/boards/explorer.rs
export const MAX_HELD = 12;
export const MAX_COMPONENTS = 8;

/** The plan's emblems, one id a copy: what Explorer opens holding. */
export function planEmblems(index: CatalogIndex, plan: Pick<Plan, 'bonus_traits'>): string[] {
  return plan.bonus_traits
    .flatMap((trait) => index.emblems.find((e) => e.trait.id === trait)?.item.id ?? [])
    .slice(0, MAX_HELD);
}

/** The ids held, sorted into what Rust takes. */
export function toHolding(index: CatalogIndex, held: readonly string[]): Holding {
  const component = (id: string) => index.item(id)?.kind === 'component';
  return {
    items: held.filter((id) => index.item(id) && !component(id)),
    components: held.filter(component),
    units: held.filter((id) => index.unit(id)),
  };
}

/** Whether one more of it can be held: a champion only once. */
export function canHold(index: CatalogIndex, held: readonly string[], id: string): boolean {
  if (held.length >= MAX_HELD) return false;
  if (index.unit(id)) return !held.includes(id);
  return (
    index.item(id)?.kind !== 'component' ||
    toHolding(index, held).components.length < MAX_COMPONENTS
  );
}

/** Without the last copy of it. */
export function letGo(held: readonly string[], id: string): string[] {
  const at = held.lastIndexOf(id);
  return held.filter((_, i) => i !== at);
}

export function countOf(ids: readonly string[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const id of ids) counts.set(id, (counts.get(id) ?? 0) + 1);
  return counts;
}

/** Whether the item can be made from these components. */
export function craftable(item: CatalogItem, components: readonly string[]): boolean {
  if (!item.components) return false;
  const [a, b] = item.components;
  const have = countOf(components);
  return a === b ? (have.get(a) ?? 0) > 1 : have.has(a) && have.has(b);
}

/** The most next items a card has room for, by how many carries share it. */
const ROOM = [6, 6, 4, 2];

/** A comp's carries as its card shows them: which items are still to be made, and as many next
 * items as fit, shared out evenly. */
export function carryRows(index: CatalogIndex, comp: ExploreComp, held: readonly string[]) {
  const have = countOf(held);
  const shown = comp.carries.map(() => 0);
  let room = ROOM[comp.carries.length - 1] ?? 1;
  for (let n = 0; n < ROOM[0]; n++)
    comp.carries.forEach((c, i) => {
      if (room <= 0 || n >= c.next.length) return;
      shown[i]++;
      room--;
    });
  return comp.carries.map((c, i) => ({
    unit_id: c.unit_id,
    items: c.item_ids.map((id) => {
      const left = have.get(id) ?? 0;
      have.set(id, left - 1);
      return { id, make: left <= 0 };
    }),
    /** The number of the item it builds next; null once it has all three. */
    slot: c.item_ids.length < 3 ? c.item_ids.length + 1 : null,
    next: c.next.slice(0, shown[i]).map((n) => ({
      ...n,
      /** A leftover component is half of it. */
      started: !!index.item(n.item_id)?.components?.some((part) => comp.left.includes(part)),
    })),
  }));
}

/** The comps for what is held. */
export const useExplorer = (
  bridge: Pick<PlannerBridge, 'explore'>,
  holding: () => Holding,
  boards: () => string | null,
  active: Ref<boolean>
) =>
  useAnswers<Holding, Exploration>(
    (held) => bridge.explore(held),
    holding,
    ({ items, components, units }) =>
      JSON.stringify([items, components, units].map((ids) => [...ids].sort())),
    boards,
    active
  );
