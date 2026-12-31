// What the Items tab shows: the builds and the items for whatever is searched. A champion on its
// own, or holding finished items, is ranked from the stats pack, so what it holds re-ranks the
// rest; anything else comes with the search's answer.
import { computed, type Ref } from 'vue';
import { useAnswers } from '../answers';
import type { PlannerBridge } from '../bridge';
import type { CatalogIndex } from '../catalog';
import type { Finder, HeldKind } from './finder';
import { byComponents, byPlain, holdItem, MAX_HELD, plainOf } from '../items';
import type { Shown } from './shown';
import {
  THIN_COPIES,
  type Builds,
  type ItemKind,
  type ItemsOn,
  type Levels,
  type OverviewPack,
  type Term,
} from '../../contract';
import { itemTerm, less, unitsOf, usualStar } from '../terms';

export interface ListedBuild {
  item_ids: string[];
  delta: number | null;
  games: number;
}
export interface ListedItem {
  id: string;
  delta: number | null;
  games: number;
  /** Of what components make, when no champion was searched: who holds it most. */
  holder: string | null;
  /** Copies searched for. */
  held: number;
}

/** A champion and the finished items it holds. */
interface Holding {
  unit: Extract<Term, { kind: 'unit' }>;
  items: string[];
}

/** The pack's builds are of the champion at any star and level: one asked for has to be its usual
 * star, at them all. */
function holdingOf(
  index: CatalogIndex,
  { question, levels }: Pick<Shown<Finder>, 'question' | 'levels'>,
  crafted: ReadonlySet<string>
): Holding | null {
  if (levels.value) return null;
  const [unit, ...more] = unitsOf(question.value);
  const items = question.value.filter((t) => t.kind !== 'unit');
  const its = (t: Term) => t.kind === 'item' && t.on === unit?.id && crafted.has(t.id);
  const fits = items.length <= MAX_HELD && items.every(its);
  const usual = unit && !unit.exact && unit.star === usualStar(index.unit(unit.id) ?? { cost: 1 });
  return usual && !more.length && fits ? { unit, items: items.map((t) => t.id) } : null;
}

/** In the order they're switched between. */
const KINDS: readonly HeldKind[] = ['completed', 'artifact', 'radiant'];

const sorted = <T extends { delta: number | null }>(rows: T[]) =>
  [...rows].sort((a, b) => (a.delta ?? Infinity) - (b.delta ?? Infinity));

export function useItemList(opts: {
  index: () => CatalogIndex;
  pack: Readonly<Ref<OverviewPack | null>>;
  bridge: Pick<PlannerBridge, 'statsBuilds'>;
  finder: Shown<Finder>;
  /** Opens Explorer on who the item among these does most for. */
  seek: (terms: Term[], levels: Levels | null) => void;
  /** Only the craftable items there are numbers for, and enough of them. */
  sure?: boolean;
}) {
  const { question, levels, answer, itemKind, tab, ask, toggle, dropLast } = opts.finder;
  const crafted = computed(() => new Set(opts.pack.value?.items));
  const holding = computed(() => holdingOf(opts.index(), opts.finder, crafted.value));

  const { result } = useAnswers<Holding | null, Builds | null>(
    async (h) => (h ? opts.bridge.statsBuilds(h.unit.id, h.items) : null),
    () => holding.value,
    JSON.stringify,
    () => (opts.pack.value ? `${opts.pack.value.patch} ${opts.pack.value.sampled_boards}` : null),
    computed(() => !!holding.value)
  );
  const ranked = computed(() =>
    holding.value && result.value?.unit_id === holding.value.unit.id ? result.value : null
  );

  /** The builds of each champion searched. */
  const builds = computed((): { unit_id: string; rows: ListedBuild[] }[] => {
    if (holding.value) {
      const rows = (ranked.value?.builds ?? []).map((b) => ({ ...b, games: b.count }));
      return rows.length ? [{ unit_id: holding.value.unit.id, rows }] : [];
    }
    return (answer.value?.explored.builds ?? []).map((b) => ({
      unit_id: b.unit_id,
      rows: b.builds.map((r) => ({
        item_ids: r.item_ids,
        delta: less(r.average, b.average),
        games: r.boards,
      })),
    }));
  });

  /** What's known of each item, emblems too. */
  const known = computed(() => {
    const out = new Map<string, { delta: number | null; games: number; holder: string | null }>();
    if (holding.value) {
      for (const r of ranked.value?.items ?? [])
        out.set(r.item_ids[0], { delta: r.delta, games: r.count, holder: null });
      return out;
    }
    const { items = [], builds = [], slams = [], average = null } = answer.value?.explored ?? {};
    const only = builds.length === 1 ? builds[0] : null;
    for (const i of only?.items ?? [])
      out.set(i.item_id, {
        delta: less(i.average, only!.average),
        games: i.boards,
        holder: null,
      });
    if (!only)
      for (const { item_id, holder, boards, ...i } of [...items, ...slams])
        out.set(item_id, { delta: less(i.average, average), games: boards, holder });
    return out;
  });
  /** The champion searched alone, once the answer is about it. */
  const only = computed(() => {
    const its = answer.value?.explored.special;
    const [unit, ...more] = unitsOf(question.value);
    return its && !more.length && unit?.id === its.unit_id ? its : null;
  });
  const onIt = ({ items, average }: ItemsOn) =>
    sorted(
      items.map((i): ListedItem => ({
        id: i.item_id,
        delta: less(i.average, average),
        games: i.boards,
        holder: null,
        held: held(i.item_id),
      }))
    );
  /** What the artifacts do for a champion searched alone. */
  const artifacts = computed(() => (only.value ? onIt(only.value.artifacts) : []));
  /** And the radiants: with items it holds, what those can be made into. */
  const radiants = computed(() => {
    if (!only.value) return [];
    const { items, average } = only.value.radiants;
    const plain = question.value.flatMap((t) =>
      t.kind === 'item' && crafted.value.has(t.id) ? [t.id] : []
    );
    const rows = items.filter((i) => !plain.length || plain.includes(plainOf(i.item_id)));
    return onIt({ average, items: rows });
  });
  const held = (id: string) => question.value.filter((t) => t.id === id).length;

  const listed = (id: string): ListedItem => ({
    id,
    delta: null,
    games: 0,
    holder: null,
    ...known.value.get(id),
    held: held(id),
  });
  /** What the components searched make, when there are any. */
  const slams = computed(() =>
    question.value.some((t) => t.kind === 'component')
      ? sorted((answer.value?.explored.slams ?? []).map((s) => listed(s.item_id)))
      : []
  );
  const inOrder = computed(() =>
    byComponents([...crafted.value].flatMap((id) => opts.index().item(id) ?? []))
  );
  /** With no champion searched, all there is of what isn't crafted, to look up. */
  const others = computed(() => {
    if (unitsOf(question.value).length) return null;
    const all = (kind: ItemKind) => opts.index().catalog.items.filter((i) => i.kind === kind);
    return {
      radiants: byPlain(all('radiant'), inOrder.value).map((i) => listed(i.id)),
      artifacts: all('artifact')
        .sort((a, b) => a.name.localeCompare(b.name))
        .map((i) => listed(i.id)),
    };
  });
  /** Every craftable item, best first; one nobody holds goes last, by its components. */
  const craftable = computed(() => {
    const rows = sorted(inOrder.value.map((i) => ({ ...listed(i.id), holder: null })));
    return opts.sure ? rows.filter((i) => i.delta !== null && i.games >= THIN_COPIES) : rows;
  });

  const lists = { completed: craftable, artifact: artifacts, radiant: radiants };
  /** The kinds to switch between, `none` with nothing known of them. Empty when there's only
   * craftable items to list. */
  const kinds = computed(() => {
    if (!artifacts.value.length && !radiants.value.length) return [];
    const none = (kind: HeldKind) =>
      !lists[kind].value.length && !(kind === 'completed' && builds.value.length);
    return KINDS.map((kind) => ({ kind, none: none(kind) }));
  });
  /** The kind picked, or the first there's any of. */
  const kind = computed((): HeldKind => {
    const some = kinds.value.filter((k) => !k.none).map((k) => k.kind);
    return some.includes(itemKind.value) ? itemKind.value : (some[0] ?? 'completed');
  });
  const items = computed(() => lists[kind.value].value);

  /** An item clicked: the last champion holds one more of it. One that's there already is let go,
   * unless the pack ranks what goes with two of it. With no champion, the question is whose it is. */
  function pick(id: string) {
    const term = itemTerm(opts.index(), id);
    const on = unitsOf(question.value).at(-1)?.id;
    if (!on) {
      const more = question.value.filter((t) => t.kind === 'trait');
      return opts.seek([...more, term], question.value.length ? levels.value : null);
    }
    if (held(id) && !holding.value) return dropLast(term);
    if (opts.index().item(id)?.kind === 'emblem') return toggle(term);
    const its = (t: Term) => t.kind === 'item' && t.on === on;
    const rest = question.value.filter((t) => !its(t) && t.kind !== 'component');
    const items = holdItem(
      question.value.filter(its).map((t) => t.id),
      id
    );
    const next = items.map((i): Term => ({ kind: 'item', id: i, on }));
    ask([...rest, ...next], holding.value ? 'items' : tab.value);
  }
  const letGo = (id: string) => dropLast(itemTerm(opts.index(), id));

  return { builds, items, others, kinds, kind, slams, known, held, pick, letGo };
}

export interface ListedEmblem {
  id: string;
  trait: string;
  delta: number;
  games: number;
}
/** The emblems a champion is known to hold, by how much better it places with each. */
export function emblemsOn(
  index: CatalogIndex,
  pack: OverviewPack | null,
  unitId: string
): ListedEmblem[] {
  const found = (pack?.emblems ?? []).flatMap(({ item_id: id, holders }) => {
    const on = holders.find((h) => h.unit_id === unitId);
    const trait = index.item(id)?.grants_trait;
    return on && trait ? [{ id, trait, delta: on.delta, games: on.count }] : [];
  });
  return found.sort((a, b) => a.delta - b.delta);
}
