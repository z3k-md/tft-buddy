// The planner's two screens as the keyboard has them: the boards with the finder beside them, and
// Explorer over both. PlannerView puts up one of them, and has the keys both share.
import { watch, type Ref } from 'vue';
import type { CatalogIndex } from './catalog';
import type { OverviewPack } from '../contract';
import type { Explorer } from './explorer/explorer';
import type { CompList } from './finder/compList';
import type { Finder } from './finder/finder';
import { boardOf, type ListedComp } from './finder/listedComp';
import type { KeyContext, ScreenKey } from './keys';
import type { Toast } from './notices';
import { unitTerm } from './rules/terms';
import { tips } from './tips/tips';
import type { usePlanActions } from './usePlanActions';

export interface Screen {
  /** What is in its search box. */
  search: () => KeyContext;
  keys: Record<ScreenKey, () => void>;
}

/** Call in setup. `close` is for an Esc with nothing left to clear. */
export function useBoardScreen(options: {
  index: Readonly<Ref<CatalogIndex | null>>;
  pack: Readonly<Ref<OverviewPack | null>>;
  finder: Finder;
  comps: CompList;
  actions: ReturnType<typeof usePlanActions>;
  toast: Toast;
  close: () => void;
}) {
  const { index, pack, finder, comps, actions, toast, close } = options;

  // Another search began: Enter is for what it finds.
  watch(finder.text, (typed) => typed && comps.mark(null));

  /** Opens a comp as a board to have a look at. */
  async function openComp(comp: ListedComp) {
    const idx = index.value;
    if (!idx) return;
    tips.close();
    comps.mark(comp.id);
    await actions.browseComp(comp.name, boardOf(idx, comp, finder.question.value));
  }

  /** A champion clicked on the board: its items. */
  function askUnit(id: string) {
    if (index.value && pack.value) finder.only(unitTerm(index.value, id), 'items');
  }
  /** A trait clicked beside the board: its champions, or a champion's own trait, that champion. */
  function askTrait(id: string, count: number) {
    const [member] = index.value?.membersOf(id) ?? [];
    const term = finder.traitTerm(id, count);
    if (term) finder.only(term, 'champions');
    else if (member) askUnit(member.id);
  }

  /** The lit match on the board, or opened as one; one that doesn't go there is searched for. Says
   * whether it went on the board that's up. */
  function enterHit(): boolean {
    const { hit, undecided } = finder;
    const idx = index.value;
    if (!hit.value || !idx) return false;
    const comp = finder.comp.value && comps.named(finder.comp.value);
    if (comp) {
      void openComp(comp);
      return false;
    }
    if (!finder.addable(hit.value)) {
      finder.take(hit.value);
      return false;
    }
    if (undecided.value) {
      toast(`Two ${undecided.value}s: ↓ to pick one`, 'info');
      return false;
    }
    const { id } = hit.value.term;
    const emblemOf = idx.item(id)?.grants_trait;
    if (emblemOf) actions.adjustEmblem(emblemOf, true);
    else actions.addUnit(id);
    return true;
  }
  /** As {@link enterHit}, for the comp the keyboard is on first. */
  function enter(): boolean {
    const row = comps.marked.value;
    if (row) void ('board' in row ? actions.loadPlan(row.board.id) : openComp(row.comp));
    else if (finder.hit.value) return enterHit();
    else if (finder.text.value.trim()) down();
    return false;
  }
  // ↑/↓ go through the matches, then on through the comps.
  function down() {
    if (comps.marked.value || !finder.move(1)) comps.move(1);
  }
  function up() {
    if (comps.marked.value) comps.move(-1);
    else finder.move(-1);
  }

  const screen: Screen = {
    search: () => ({ typed: !!finder.text.value, matches: !!finder.hit.value }),
    keys: {
      up,
      down,
      previousTab: () => finder.step(-1),
      nextTab: () => finder.step(1),
      enter: () => {
        if (enter()) finder.text.value = '';
      },
      enterMore: enter,
      filter: () => finder.take(finder.hit.value),
      erase: () => {
        if (!finder.erase()) actions.removeLast();
      },
      back: () => {
        if (!finder.back()) close();
      },
    },
  };
  return { ...screen, openComp, enterHit, askUnit, askTrait };
}

/** `close` is for an Esc with nothing left to clear. */
export const explorerScreen = (explorer: Explorer, close: () => void): Screen => ({
  search: () => ({ typed: !!explorer.text.value, matches: explorer.hits.value.length > 0 }),
  keys: {
    up: () => explorer.move(-1),
    down: () => explorer.move(1),
    previousTab: () => explorer.step(-1),
    nextTab: () => explorer.step(1),
    enter: () => explorer.take(),
    enterMore: () => explorer.take(),
    filter: () => explorer.take(),
    erase: explorer.filters.erase,
    back: () => {
      if (!explorer.back()) close();
    },
  },
});
