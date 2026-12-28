// `bun test`. What the screen counts from the active plan, over the frozen Set 19 set pack.
import { describe, expect, test } from 'bun:test';
import pack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from './catalog';
import { createMockBridge } from './mock';
import { viewPlan } from './planView';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { Plan, PlanState } from './types';

const catalog = catalogFromSetpack(pack as SetPackJson);
const index = new CatalogIndex(catalog);
const base = await createMockBridge({ catalog }).state();
const baron = index.units.find((u) => u.slots === 2)!;
const jinx = index.unit('DA_Jinx19')!;

function view(active: Partial<Plan>, state: Partial<PlanState> = {}) {
  return viewPlan(index, { ...base, ...state, active: { ...base.active, ...active } }, null);
}
const units = (...ids: string[]) => ids.map((unit_id) => ({ unit_id, hex: null }));

describe('viewPlan', () => {
  test('two copies take two places in the team and count once for their traits', () => {
    const plan = view({ units: units(jinx.id, jinx.id), bonus_traits: [] });
    expect(plan.copies.get(jinx.id)).toBe(2);
    expect(plan.teamSize).toBe(2);
    expect(jinx.traits.map((t) => plan.byTrait.get(t)?.count)).toEqual(jinx.traits.map(() => 1));
  });

  test('Baron Nashor takes two places', () => {
    expect(view({ units: units(baron.id, jinx.id) }).teamSize).toBe(3);
  });

  test('an emblem adds to its trait', () => {
    const { trait } = index.emblems[0];
    const plan = view({ units: [], bonus_traits: [trait.id, trait.id] });
    expect(plan.byTrait.get(trait.id)).toMatchObject({ count: 2, bonus: 2 });
  });

  test('the plan the highlights are on is named only while another is open', () => {
    const other = base.saved.find((p) => p.id !== base.active.id)!;
    expect(view({}).followed).toBeNull();
    expect(view({}, { followed_id: other.id }).followed).toBe(other.name);
  });
});
