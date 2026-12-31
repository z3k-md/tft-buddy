// The planner's live data for one screen: the catalog (indexed, with this game's Collab group once
// it is known), the latest PlanState, the Collab status, and `send`,
// which puts an edit through the bridge with the revision last rendered.
// Edits run one at a time, in order, so fast typing (`jin↵ lux↵`) never races a revision.
import { shallowRef } from 'vue';
import { errorText } from '../errors';
import { useSubscriptions } from '../lifecycle';
import type { PlannerBridge } from './bridge';
import { asEditError } from './bridge';
import { CatalogIndex } from './catalog';
import { withCollab } from './finder/collab';
import { GameText, withLiveBreakpoints } from './tips/gamedata';
import { latest } from '../ui/latest';
import type {
  BoardSeen,
  Catalog,
  CollabStatus,
  EditError,
  EditOutcome,
  PlanEdit,
  PlanState,
  SnapshotOutcome,
} from '../contract';

/**
 * What becomes of an edit when the plan changed first. `retry`: it means the same on any board, so
 * it runs on the latest one. `refuse`: it takes something away, so a change this screen hasn't seen
 * stops it. `pinned`: it points at a unit by index, so it runs only on the board the player saw.
 */
const WHEN_STALE: Record<PlanEdit['kind'], 'retry' | 'refuse' | 'pinned'> = {
  add: 'retry',
  adjust_bonus: 'retry',
  new: 'retry',
  save_as: 'retry',
  duplicate: 'retry',
  load: 'retry',
  light: 'retry',
  light_only: 'retry',
  rename: 'retry',
  import: 'retry',
  add_comp: 'retry',
  fill: 'refuse',
  clear: 'refuse',
  undo: 'refuse',
  delete: 'refuse',
  close: 'refuse',
  remove: 'pinned',
  replace: 'pinned',
  place: 'pinned',
  swap: 'pinned',
  place_summon: 'pinned',
};

/** An edit, or one worked out from the state it runs against (so it can't aim at a stale index). */
export type EditRequest = PlanEdit | ((s: PlanState) => PlanEdit | null);
export type Planner = ReturnType<typeof usePlanner>;

export function usePlanner(bridge: PlannerBridge, onError: (e: EditError) => void) {
  const index = shallowRef<CatalogIndex | null>(null);
  const state = shallowRef<PlanState | null>(null);
  const loadError = shallowRef<string | null>(null);
  /** The game's tooltip text; null until it loads, or when there is none. */
  const text = shallowRef<GameText | null>(null);
  /** This game's Collab group as far as the game has shown it; null when the set has none. */
  const collab = shallowRef<CollabStatus | null>(null);
  /** The champions ticked off this match: the shop has stopped marking them. */
  const done = shallowRef<ReadonlySet<string>>(new Set());
  /** The board Snapshot would copy; null until Rust says. */
  const board = shallowRef<BoardSeen | null>(null);
  /** Everyone the player had at the last snapshot, bench too, with their best star. */
  const held = shallowRef<ReadonlyMap<string, number>>(new Map());
  const keep = useSubscriptions();

  // Each edit's state comes twice, returned and broadcast: the copy already shown is skipped,
  // so an edit renders once. Within a revision only dirty and error can change.
  const accept = (s: PlanState) => {
    const cur = state.value;
    if (cur && s.revision < cur.revision) return;
    if (cur && s.revision === cur.revision && s.dirty === cur.dirty && s.error === cur.error)
      return;
    state.value = s;
  };

  // The index is the catalog with the game text's breakpoints and the game's Collab group,
  // rebuilt when any of them arrives or changes.
  let catalog: Catalog | null = null;
  function reindex() {
    if (!catalog) return;
    const t = text.value;
    const live = withCollab(withLiveBreakpoints(catalog, t), collab.value);
    const styleAt = (id: string, count: number) => t?.styleAt(id, count) ?? null;
    index.value = new CatalogIndex(live, t?.unlockable, styleAt);
  }

  async function load() {
    try {
      const [c, s] = await Promise.all([bridge.catalog(), bridge.state()]);
      catalog = c;
      reindex();
      accept(s);
    } catch (e) {
      loadError.value = errorText(e);
    }
  }

  // Until it comes, tooltips show names and traits only.
  const gameText = latest(
    () => bridge.gamedata(),
    (data) => {
      text.value = data ? new GameText(data) : null;
      reindex();
    }
  );

  // Every shop read can change the status; the index only when the group does. Until it comes,
  // Collab stays lobby-dependent.
  const collabStatus = latest(
    () => bridge.collab(),
    (c) => {
      const regroup = c?.group !== collab.value?.group;
      collab.value = c;
      if (regroup) reindex();
    }
  );
  /** Picks this game's Collab group; null goes back to what the game shows. */
  async function pickCollab(group: number | null) {
    collabStatus.accept(await bridge.pickCollab(group));
  }

  const ticks = latest(
    () => bridge.done(),
    (unit_ids) => (done.value = new Set(unit_ids))
  );
  /** Ticks a champion off for the match, or has the shop mark it again. */
  async function setDone(unit_id: string, on: boolean) {
    ticks.accept(await bridge.setDone(unit_id, on));
  }

  const boardSeen = latest(
    () => bridge.board(),
    (b) => {
      board.value = b;
      // The match is over, or none has been seen yet.
      if (!b.units) held.value = new Map();
    }
  );

  void load();
  void ticks.load();
  void boardSeen.load();
  void gameText.load();
  void collabStatus.load();
  // Without events the screen still works from edit outcomes.
  void keep(bridge.onState(accept));
  void keep(bridge.onGamedata(() => void gameText.load()));
  void keep(bridge.onCollab(collabStatus.accept));
  void keep(bridge.onDone(ticks.accept));
  void keep(bridge.onBoard(boardSeen.accept));

  let queue: Promise<unknown> = Promise.resolve();

  /** Applies an edit; null when Rust refused it (onError has been told why) or a worked-out edit
   * found nothing to do. */
  function send(request: EditRequest): Promise<EditOutcome | null> {
    const seen = state.value?.revision;
    const run = async (retried: boolean): Promise<EditOutcome | null> => {
      const s = state.value;
      const lazy = typeof request === 'function';
      const edit = lazy ? s && request(s) : request;
      if (!s || !edit) return null;
      // One worked out from the state aims its index afresh on each try.
      const aimed = lazy && WHEN_STALE[edit.kind] === 'pinned';
      const rule = aimed ? 'retry' : WHEN_STALE[edit.kind];
      try {
        const out = await bridge.edit(rule === 'pinned' ? (seen ?? s.revision) : s.revision, edit);
        accept(out.state);
        return out;
      } catch (raw) {
        const err = asEditError(raw);
        if (err.code !== 'stale_revision') {
          onError(err);
          return null;
        }
        // Without an answer the old state stays; the error below says what happened.
        await bridge.state().then(accept, () => undefined);
        if (rule === 'retry' && !retried) return run(true);
        onError({ code: err.code, message: 'The plan changed elsewhere. Try again.' });
        return null;
      }
    };
    return inTurn(() => run(false));
  }

  /** Runs `job` once the edits sent before it are through. */
  function inTurn<T>(job: () => Promise<T>): Promise<T> {
    const p = queue.then(job, job);
    queue = p;
    return p;
  }

  /** Copies the player's board in the game into the planner, in turn with the edits; null when
   * Rust refused (onError has been told why). */
  function snapshot(): Promise<SnapshotOutcome | null> {
    return inTurn(async () => {
      try {
        const out = await bridge.snapshot();
        accept(out.state);
        held.value = new Map(out.held.map((h) => [h.unit_id, h.star]));
        return out;
      } catch (e) {
        onError(asEditError(e));
        return null;
      }
    });
  }

  return {
    index,
    state,
    loadError,
    text,
    collab,
    pickCollab,
    done,
    setDone,
    board,
    held,
    snapshot,
    send,
  };
}
