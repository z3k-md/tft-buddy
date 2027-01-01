// What the Items tab shows: the builds and the items for whatever is searched. A champion on its
// own, or holding finished items, is ranked from the stats pack, so what it holds re-ranks the
// rest; anything else comes with the search's answer.
import { computed, type Ref } from 'vue';
import { useAnswers } from '../answers';
import type { PlannerBridge } from '../bridge';
import type { CatalogIndex } from '../catalog';
import type { Finder, HeldKind } from './finder';
import { byComponents, byPlain, holdItem, MAX_HELD, plainOf } from '../rules/items';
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
import { itemsOf, itemTerm, mergeTerms, onlyUnit, unitsOf, usualStar } from '../rules/terms';
import { less } from '../../ui/numbers';

export interface ListedBuild {
  item_ids: string[];
  delta: number | null;
  games: number;
}
/** What's known of an item. */
interface Known {
  delta: number | null;
  games: number;
}
export interface ListedItem extends Known {
  id: string;
  /** Copies searched for. */
  held: number;
  /** Who holds it most, where that's listed. */
  holder?: string | null;
}

/** A champion and the finished items it holds. */
interface Holding {
  unit_id: string;
  items: string[];
}

/** The pack's builds are of the champion at any star and level: one asked for has to be its usual
 * star, at them all. */
function holdingOf(
  index: CatalogIndex,
  { question, levels }: Pick<Shown<Finder>, 'question' | 'levels'>,
  crafted: ReadonlySet<string>
): Holding | null {
  const unit = onlyUnit(question.value);
  if (!unit || levels.value || unit.exact || unit.star !== usualStar(index, unit.id)) return null;
  const more = question.value.filter((t) => t !== unit);
  const holds = (t: Term) => t.kind === 'item' && t.on === unit.id && crafted.has(t.id);
  if (more.length > MAX_HELD || !more.every(holds)) return null;
  return { unit_id: unit.id, items: itemsOf(more) };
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
  /** One more of a trait's emblem on the board, or one less. */
  adjustEmblem: (traitId: string, add: boolean) => void;
  /** Only the craftable items there are numbers for, and enough of them. */
  sure?: boolean;
}) {
  const { question, levels, answer, itemKind, tab, ask, dropLast } = opts.finder;
  const crafted = computed(() => new Set(opts.pack.value?.items));
  const holding = computed(() => holdingOf(opts.index(), opts.finder, crafted.value));

  const { result } = useAnswers<Holding | null, Builds | null>({
    question: () => holding.value,
    ask: async (h) => (h ? opts.bridge.statsBuilds(h.unit_id, h.items) : null),
    boards: () =>
      opts.pack.value ? `${opts.pack.value.patch} ${opts.pack.value.sampled_boards}` : null,
    active: computed(() => !!holding.value),
  });
  const ranked = computed(() =>
    holding.value && result.value?.unit_id === holding.value.unit_id ? result.value : null
  );

  /** The builds of each champion searched. */
  const builds = computed((): { unit_id: string; rows: ListedBuild[] }[] => {
    if (holding.value) {
      const rows = (ranked.value?.builds ?? []).map((b) => ({ ...b, games: b.count }));
      return rows.length ? [{ unit_id: holding.value.unit_id, rows }] : [];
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

  /** What the answer has on a champion's items, when it's of one. */
  const builtOn = computed(() => {
    const [one, ...more] = answer.value?.explored.builds ?? [];
    return one && !more.length ? one : null;
  });
  /** What's known of each item, emblems too. */
  const known = computed((): ReadonlyMap<string, Known> => {
    if (holding.value) {
      const rows = ranked.value?.items ?? [];
      return new Map(rows.map((r) => [r.item_ids[0], { delta: r.delta, games: r.count }]));
    }
    const { items = [], slams = [], average = null } = answer.value?.explored ?? {};
    const on = builtOn.value ?? { items: [...items, ...slams], average };
    return new Map(
      on.items.map((i) => [i.item_id, { delta: less(i.average, on.average), games: i.boards }])
    );
  });
  const held = (id: string) => question.value.filter((t) => t.id === id).length;
  const listed = (id: string): ListedItem => ({
    id,
    delta: null,
    games: 0,
    ...known.value.get(id),
    held: held(id),
  });
  /** Who holds each item most, unless it's asked of one champion. */
  const holders = computed(() => {
    const { items = [], slams = [] } = answer.value?.explored ?? {};
    return new Map(builtOn.value ? [] : [...items, ...slams].map((i) => [i.item_id, i.holder]));
  });
  const withHolder = (id: string): ListedItem => ({
    ...listed(id),
    holder: holders.value.get(id),
  });

  /** The artifacts and radiants of the only champion searched, once the answer is about it. */
  const special = computed(() => {
    const found = answer.value?.explored.special;
    return found && found.unit_id === onlyUnit(question.value)?.id ? found : null;
  });
  const listedOn = ({ items, average }: ItemsOn) =>
    sorted(
      items.map((i): ListedItem => ({
        id: i.item_id,
        delta: less(i.average, average),
        games: i.boards,
        held: held(i.item_id),
      }))
    );
  const artifacts = computed(() => (special.value ? listedOn(special.value.artifacts) : []));
  /** With items it holds, what those can be made into. */
  const radiants = computed(() => {
    if (!special.value) return [];
    const { items, average } = special.value.radiants;
    const plain = itemsOf(question.value).filter((id) => crafted.value.has(id));
    const rows = items.filter((i) => !plain.length || plain.includes(plainOf(i.item_id)));
    return listedOn({ average, items: rows });
  });
  /** What the components searched make, when there are any. */
  const slams = computed(() =>
    question.value.some((t) => t.kind === 'component')
      ? sorted((answer.value?.explored.slams ?? []).map((s) => withHolder(s.item_id)))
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
      radiants: byPlain(all('radiant'), inOrder.value).map((i) => withHolder(i.id)),
      artifacts: all('artifact')
        .sort((a, b) => a.name.localeCompare(b.name))
        .map((i) => withHolder(i.id)),
    };
  });
  /** Every craftable item, best first; one nobody holds goes last, by its components. */
  const craftable = computed(() => {
    const rows = sorted(inOrder.value.map((i) => listed(i.id)));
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

  /** An item clicked: the last champion holds one more of it. One it has already, or anyone, is let
   * go, unless the pack ranks what goes with two of it. With no champion, the question is whose it
   * is. */
  function pick(id: string) {
    const term = itemTerm(opts.index(), id);
    const on = unitsOf(question.value).at(-1)?.id;
    if (!on) {
      const more = question.value.filter((t) => t.kind === 'trait');
      return opts.seek([...more, term], question.value.length ? levels.value : null);
    }
    const there = question.value.findLastIndex(
      (t) => t.id === id && (t.kind !== 'item' || !t.on || t.on === on)
    );
    if (there >= 0 && !holding.value) return ask(question.value.toSpliced(there, 1), tab.value);
    if (opts.index().item(id)?.kind === 'emblem') return opts.finder.pick(term);
    const holds = (t: Term) => t.kind === 'item' && t.on === on;
    const rest = question.value.filter((t) => !holds(t) && t.kind !== 'component');
    const items = holdItem(itemsOf(question.value.filter(holds)), id);
    const next = items.map((i): Term => ({ kind: 'item', id: i, on }));
    ask(mergeTerms(rest, next), holding.value ? 'items' : tab.value);
  }
  /** An item for the board, or off it. It takes only emblems: another is picked, or let go. */
  const emblemOf = (id: string) => opts.index().item(id)?.grants_trait;
  function put(id: string) {
    const trait = emblemOf(id);
    if (trait) opts.adjustEmblem(trait, true);
    else pick(id);
  }
  function letGo(id: string) {
    const trait = emblemOf(id);
    if (trait) opts.adjustEmblem(trait, false);
    else dropLast(itemTerm(opts.index(), id));
  }

  return { builds, items, others, kinds, kind, slams, known, listed, pick, put, letGo };
}
