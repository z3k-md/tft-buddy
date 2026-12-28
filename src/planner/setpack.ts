// The bundled set pack (data/setpack.json) as a Catalog, the way crates/planner's
// `Catalog::from_setpack` maps it. Rust builds the real catalog; this lets the mock bridge and
// the tests use all 94 units without the app.
import type { Catalog, CatalogItem, ItemKind, Role } from './types';
import { ITEM_KINDS, LOBBY_DEPENDENT, SUMMONS, traitKindOf } from './types';

export interface SetPackJson {
  set: number;
  version: string;
  units: {
    id: string;
    name: string;
    base_name: string;
    cost: number;
    traits: string[];
    icon: string | null;
    range?: number | null;
    footprint?: number;
    role?: string | null;
    planner_id?: number | null;
  }[];
  traits: { id: string; name: string; breakpoints: number[]; icon: string | null }[];
  items: {
    id: string;
    name: string;
    category: string;
    components: [string, string] | null;
    trait: string | null;
    icon: string | null;
  }[];
}

/**
 * `Role::from_raw`: everything up to `Role_` and from the next `_` on is dropped, and the rest
 * matched by its suffix, ignoring the damage prefix.
 */
function roleFromRaw(raw: string | null | undefined): Role {
  const s = raw ?? '';
  const at = s.indexOf('Role_');
  const r = (at < 0 ? s : s.slice(at + 'Role_'.length)).split('_')[0];
  if (/Tank$/.test(r)) return 'tank';
  if (/Fighter$/.test(r)) return 'fighter';
  if (/(Reaper|Assassin)$/.test(r)) return 'assassin';
  if (/Caster$/.test(r)) return 'caster';
  if (/(Carry|Marksman)$/.test(r)) return 'carry';
  if (/Specialist$/.test(r)) return 'specialist';
  return 'unknown';
}

/** Breakpoints `[1]`: a one-unit trait's. */
const oneTier = (b: readonly number[]) => b.length === 1 && b[0] === 1;

export function catalogFromSetpack(pack: SetPackJson): Catalog {
  const carriers = new Map<string, number>();
  for (const u of pack.units) for (const t of u.traits) carriers.set(t, (carriers.get(t) ?? 0) + 1);
  const kindOf = (c: string): ItemKind =>
    (ITEM_KINDS as readonly string[]).includes(c.toLowerCase())
      ? (c.toLowerCase() as ItemKind)
      : 'special';
  const items: CatalogItem[] = pack.items.map((i) => ({
    id: i.id,
    name: i.name,
    kind: kindOf(i.category),
    components: i.components,
    grants_trait: i.trait,
    icon: i.icon,
  }));
  const traitIcon = new Map(pack.traits.map((t) => [t.id, t.icon]));
  return {
    set: pack.set,
    version: pack.version,
    summons: SUMMONS.filter(([, , trait]) => traitIcon.has(trait)).map(
      ([id, name, trait_id, count, empowers_adjacent]) => ({
        id,
        name,
        trait_id,
        count,
        empowers_adjacent,
        icon: traitIcon.get(trait_id) ?? null,
      })
    ),
    units: pack.units
      .map((u) => ({
        id: u.id,
        name: u.name,
        base_name: u.base_name,
        cost: u.cost,
        traits: u.traits,
        range: u.range ?? null,
        role: roleFromRaw(u.role),
        slots: Math.max(1, u.footprint ?? 1),
        planner_id: u.planner_id ?? null,
        icon: u.icon,
      }))
      .sort((a, b) => a.cost - b.cost || a.name.localeCompare(b.name)),
    traits: pack.traits
      .map((t) => ({
        id: t.id,
        name: t.name,
        breakpoints: t.breakpoints,
        unique: carriers.get(t.id) === 1 && oneTier(t.breakpoints),
        kind: traitKindOf(t.id, (carriers.get(t.id) ?? 0) <= 1 && oneTier(t.breakpoints)),
        lobby_dependent: LOBBY_DEPENDENT.includes(t.id),
        icon: t.icon,
      }))
      .sort((a, b) => a.name.localeCompare(b.name)),
    items: items.sort(
      (a, b) =>
        ITEM_KINDS.indexOf(a.kind) - ITEM_KINDS.indexOf(b.kind) || a.name.localeCompare(b.name)
    ),
  };
}
