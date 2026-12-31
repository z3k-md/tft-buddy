// The catalog, indexed for the planner's screens: lookups by id, and the folded names search
// matches against. Built once per catalog; nothing here changes a plan.
import type {
  Catalog,
  CatalogItem,
  CatalogSummon,
  CatalogTrait,
  CatalogUnit,
  ItemKind,
  TraitKind,
} from '../contract';

/** An emblem and the trait it grants. */
export interface Emblem {
  item: CatalogItem;
  trait: CatalogTrait;
}

/**
 * A name folded for matching, as the Rust side's `name_key`: lowercase letters and digits only,
 * so "K/DA Akali" is "kdaakali", "Cho'Gath" is "chogath" and "Tear Of The Goddess" finds
 * "Tear of the Goddess".
 */
export function nameKey(name: string): string {
  return name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
}

/** The kinds of shared trait, in the order the screens list them, with their headings. */
export const TRAIT_KINDS = [
  ['origin', 'Origins'],
  ['class', 'Classes'],
] as const;

/** The headings of the kinds of item the screens list. */
export const ITEM_HEADINGS = {
  completed: 'Craftable',
  emblem: 'Emblems',
  artifact: 'Artifacts',
  radiant: 'Radiants',
} as const satisfies Partial<Record<ItemKind, string>>;

/** Riot's style for a trait at a count, where the game's text has it. */
type GameStyle = (traitId: string, count: number) => number | null;

/** The style of a tier as the game's own data falls: one breakpoint is unique, the top is gold
 * (prismatic for five or more tiers, whose second-to-top is gold), the first bronze, the rest
 * silver. */
function styleOfTier(tier: number, tiers: number): number {
  if (tier === 0) return 0;
  if (tiers === 1) return 3;
  if (tier === tiers) return tiers >= 5 ? 5 : 4;
  if (tiers >= 5 && tier === tiers - 1) return 4;
  return tier === 1 ? 1 : 2;
}

export class CatalogIndex {
  readonly catalog: Catalog;
  readonly units: readonly CatalogUnit[];
  readonly traits: readonly CatalogTrait[];
  /** Traits an emblem grants, in catalog (name) order: the ones a plan can add one to
   * (Rust's `Catalog::has_emblem`). */
  readonly emblemTraits: readonly CatalogTrait[];
  /** Every emblem with its trait, by the trait's name. */
  readonly emblems: readonly Emblem[];
  /** Every trait has a kind, so the screens can split origins from classes. */
  readonly hasKinds: boolean;
  private unitById = new Map<string, CatalogUnit>();
  private traitById = new Map<string, CatalogTrait>();
  private itemById = new Map<string, CatalogItem>();
  private summonById = new Map<string, CatalogSummon>();
  /** Trait id → the units that list it, by cost then name. */
  private members = new Map<string, CatalogUnit[]>();

  constructor(
    catalog: Catalog,
    /** The champions the game keeps locked until a condition is met, by id: each wears a padlock. */
    readonly unlockable: ReadonlySet<string> = new Set(),
    private gameStyle: GameStyle = () => null
  ) {
    this.catalog = catalog;
    this.units = catalog.units;
    this.traits = catalog.traits;
    for (const u of catalog.units) this.unitById.set(u.id, u);
    for (const t of catalog.traits) this.traitById.set(t.id, t);
    for (const i of catalog.items) this.itemById.set(i.id, i);
    for (const s of catalog.summons) this.summonById.set(s.id, s);
    for (const u of catalog.units) {
      for (const t of u.traits) {
        const list = this.members.get(t) ?? [];
        list.push(u);
        this.members.set(t, list);
      }
    }
    const granted = new Set(
      catalog.items.filter((i) => i.kind === 'emblem').map((i) => i.grants_trait)
    );
    this.emblemTraits = catalog.traits.filter((t) => granted.has(t.id));
    this.emblems = catalog.items
      .flatMap((item) => {
        const t =
          item.kind === 'emblem' && item.grants_trait && this.traitById.get(item.grants_trait);
        return t ? [{ item, trait: t }] : [];
      })
      .sort((a, b) => a.trait.name.localeCompare(b.trait.name));
    this.hasKinds = catalog.traits.length > 0 && catalog.traits.every((t) => t.kind !== null);
  }

  /** The shared traits of a kind, or all of them for null, by name. A unit's own trait (one
   * tier of one unit) is never shared. */
  shared(kind: Exclude<TraitKind, 'unique'> | null): CatalogTrait[] {
    const own = (t: CatalogTrait) =>
      t.kind === 'unique' || (t.breakpoints.length === 1 && t.breakpoints[0] === 1);
    return this.traits.filter((t) => (kind ? t.kind === kind : !own(t)));
  }

  unit(id: string): CatalogUnit | undefined {
    return this.unitById.get(id);
  }

  /** Team slots a unit takes: 1 for one the catalog doesn't know. */
  slots(id: string): number {
    return this.unitById.get(id)?.slots ?? 1;
  }

  trait(id: string): CatalogTrait | undefined {
    return this.traitById.get(id);
  }

  item(id: string): CatalogItem | undefined {
    return this.itemById.get(id);
  }

  /** A champion's or an item's name; the id itself for one the catalog doesn't know. */
  nameOf(id: string): string {
    return this.unit(id)?.name ?? this.item(id)?.name ?? id;
  }

  /** The same, but an emblem goes by its trait's name alone. */
  shortNameOf(id: string): string {
    return this.trait(this.item(id)?.grants_trait ?? '')?.name ?? this.nameOf(id);
  }

  /** Whether a plan can add one to this trait. */
  hasEmblem(traitId: string): boolean {
    return this.emblemTraits.some((t) => t.id === traitId);
  }

  summon(id: string): CatalogSummon | undefined {
    return this.summonById.get(id);
  }

  /** Riot's style for a trait at a count: 0 inactive, 1 bronze, 2 silver, 3 unique, 4 gold,
   * 5 prismatic. */
  styleOf(traitId: string, count: number): number {
    const steps = this.trait(traitId)?.breakpoints ?? [];
    const reached = steps.filter((at) => at <= count).length;
    return this.gameStyle(traitId, count) ?? styleOfTier(reached, steps.length);
  }

  /** The units that list a trait. */
  membersOf(traitId: string): readonly CatalogUnit[] {
    return this.members.get(traitId) ?? [];
  }
}

/** The one order champions show in wherever a comp lists them: cheapest first, then by name. */
export function byCostThenName(
  a: Pick<CatalogUnit, 'cost' | 'name'>,
  b: Pick<CatalogUnit, 'cost' | 'name'>
): number {
  return a.cost - b.cost || a.name.localeCompare(b.name);
}
