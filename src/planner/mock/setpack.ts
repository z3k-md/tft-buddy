// The bundled set pack (data/setpack.json) as a Catalog, the way crates/planner's
// `Catalog::from_setpack` maps it. Rust builds the real catalog; this lets the mock bridge and
// the tests use all 94 units without the app.
import type { Catalog, CatalogItem, ItemKind, Role, TraitKind } from '../../contract';

/** In the order Rust lists them (`ItemKind`). */
const ITEM_KINDS: readonly ItemKind[] = [
  'component',
  'completed',
  'radiant',
  'artifact',
  'emblem',
  'special',
];

/** Trait ids whose members depend on the lobby (Collab): tallies count only fixed contributions. */
const LOBBY_DEPENDENT: readonly string[] = ['DA_Collab19'];

/** Set 19's origins and classes, as Rust's `ORIGINS` and `CLASSES` (crates/planner catalog.rs). */
const ORIGINS: readonly string[] = [
  'DA_Collab19',
  'DA_DemonVision19',
  'DA_EDM19',
  'DA_GlitterBomb19',
  'DA_Heartsteel19',
  'DA_Heavenscale19',
  'DA_Illbeats19',
  'DA_IonicSpark19',
  'DA_Jazz19',
  'DA_KDA19',
  'DA_OceanSong19',
  'DA_Pentakill19',
  'DA_RnB19',
  'DA_TrueDamage19',
  'DA_Virtuosos19',
];
const CLASSES: readonly string[] = [
  'DA_Arcanist19',
  'DA_Bodyguard19',
  'DA_Choreographer19',
  'DA_Encore19',
  'DA_Frontman19',
  'DA_Hitmaker19',
  'DA_Juggernaut19',
  'DA_Manager19',
  'DA_Mosher19',
  'DA_Prodigy19',
  'DA_Renegade19',
  'DA_Swiftstriker19',
  'DA_Trickshot19',
];

/** Rust's `TraitKind::of`: Unique for a one-unit trait, else from ORIGINS and CLASSES. */
function traitKindOf(id: string, oneUnit: boolean): TraitKind | null {
  if (oneUnit) return 'unique';
  if (ORIGINS.includes(id)) return 'origin';
  if (CLASSES.includes(id)) return 'class';
  return null;
}

/**
 * Units a trait puts on the board once enough of its units are planned, which the set pack
 * leaves out, as [id, name, trait id, count, empowers adjacent]: Set 19's Rock summons the
 * Infernal Idol (named just Idol) at 3, and Beach Pop gives the Maracas at 3 and the Pan Flute at 5, instruments
 * that empower the allies next to them.
 */
const SUMMONS: readonly (readonly [string, string, string, number, boolean])[] = [
  ['TFT19_Demonvision_InfernalIdol', 'Idol', 'DA_DemonVision19', 3, false],
  ['TFT19_Maracas', 'Maracas', 'DA_OceanSong19', 3, true],
  ['TFT19_Panflute', 'Pan Flute', 'DA_OceanSong19', 5, true],
];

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
    ITEM_KINDS.find((k) => k === c.toLowerCase()) ?? 'special';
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
