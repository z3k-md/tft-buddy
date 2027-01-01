// What the text in the search box can mean, over the terms already there, and which of it is lit.
import { computed, ref, type Ref } from 'vue';
import { nameKey, type CatalogIndex } from '../catalog';
import type { OverviewPack, StatsComp, Term } from '../../contract';
import { NOTHING, TermSearch, type TermHit } from '../search/termSearch';

/** How often each champion is on the pack's usual boards. */
function playedUnits(comps: readonly StatsComp[]): Map<string, number> {
  const played = new Map<string, number>();
  for (const c of comps)
    for (const id of c.lineups.at(-1)?.unit_ids ?? c.core)
      played.set(id, (played.get(id) ?? 0) + c.count);
  return played;
}

export function useMatches(
  index: Readonly<Ref<CatalogIndex | null>>,
  pack: Readonly<Ref<OverviewPack | null>>,
  terms: Readonly<Ref<readonly Term[]>>
) {
  const search = computed(() => {
    const { comps = [] } = pack.value ?? {};
    return index.value && new TermSearch(index.value, playedUnits(comps), comps);
  });
  const typed = ref('');
  /** The lit match, and whether the player moved to it. */
  const lit = ref(0);
  const moved = ref(false);
  const text = computed({
    get: () => typed.value,
    set: (value) => {
      typed.value = value;
      lit.value = 0;
      moved.value = false;
    },
  });

  const reading = computed(() => {
    const read = typed.value.trim() && search.value?.read(typed.value, terms.value);
    if (!read) return NOTHING;
    if (pack.value) return read;
    // Without stats an item says nothing, unless it goes on the board.
    const says = ({ term }: TermHit) =>
      term.kind === 'unit' || term.kind === 'trait' || isEmblem(term.id);
    return { ...read, hits: read.hits.filter(says) };
  });
  const isEmblem = (id: string) => index.value?.item(id)?.kind === 'emblem';
  const hits = computed(() => reading.value.hits);

  /** The match the pointer chose. */
  function light(at: number) {
    lit.value = at;
    moved.value = true;
  }
  /** ↑/↓ through the matches; false at their end. */
  function move(by: 1 | -1): boolean {
    const to = lit.value + by;
    if (to < 0 || to >= hits.value.length) return false;
    light(to);
    return true;
  }
  /** The name two champions share ("Akali") while neither has been picked. */
  const undecided = computed(() => {
    const [a, b] = hits.value.map((h) => index.value?.unit(h.term.id)?.base_name);
    return !moved.value && a && a === b && nameKey(a) === nameKey(typed.value) ? a : null;
  });
  /** Whether a match goes on the board: a champion or an emblem, typed alone. */
  function addable({ term, comp }: TermHit): boolean {
    if (comp || reading.value.done.length) return false;
    return term.kind === 'unit' || isEmblem(term.id);
  }
  /** The terms a match stands for: with those typed before it, but a comp's name is all of what's
   * typed. */
  const termsOf = (hit: TermHit) =>
    (hit.comp ? [hit] : [...reading.value.done, hit]).map((h) => h.term);

  return {
    search,
    text,
    hits,
    hit: computed<TermHit | undefined>(() => hits.value[lit.value]),
    lit,
    light,
    move,
    undecided,
    addable,
    termsOf,
  };
}
