// `bun test`. The set pack read as Rust's catalog reads it: Rust builds the same entries of
// `catalog.json` from the same frozen pack (crates/planner/tests/store/catalog.rs).
import { expect, test } from 'bun:test';
import shared from '../../../crates/planner/tests/fixtures/catalog.json';
import pack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { catalogFromSetpack, type SetPackJson } from './setpack';

test('the frozen pack gives every entry of the shared catalog', () => {
  const catalog = catalogFromSetpack(pack as SetPackJson);
  for (const list of ['units', 'traits', 'items', 'summons'] as const) {
    const entries = new Map<string, unknown>(catalog[list].map((entry) => [entry.id, entry]));
    for (const entry of shared[list]) expect(entries.get(entry.id)).toEqual(entry);
  }
});

test('a role is read without its damage prefix and variant', () => {
  const [unit] = (pack as SetPackJson).units;
  const roleOf = (role: string | null) =>
    catalogFromSetpack({ ...(pack as SetPackJson), units: [{ ...unit!, role }] }).units[0]!.role;
  expect(roleOf('DA_Role_AttackTank_Manaless')).toBe('tank');
  expect(roleOf('DA_Role_AttackSpecialist_Time')).toBe('specialist');
  expect(roleOf('DA_Role_MagicCaster_Overflow')).toBe('caster');
  expect(roleOf('ADCarry')).toBe('carry');
  expect(roleOf('HReaper')).toBe('assassin');
  expect(roleOf('DA_Role_Mystery')).toBe('unknown');
  expect(roleOf(null)).toBe('unknown');
});
