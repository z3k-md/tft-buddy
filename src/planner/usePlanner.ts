// The planner's live data for one screen: the catalog (indexed, with its searcher, and with this
// game's Collab group once it is known), the latest PlanState, the Collab status, and `send`,
// which puts an edit through the bridge with the revision last rendered.
// Edits run one at a time, in order, so fast typing (`jin↵ lux↵`) never races a revision.
import { shallowRef } from 'vue';
import { errorText } from '../errors';
import { useSubscriptions } from '../lifecycle';
import type { PlannerBridge } from './bridge';
import { asEditError } from './bridge';
import { CatalogIndex } from './catalog';
import { withCollab } from './collab';
import { GameText, withLiveBreakpoints } from './gamedata';
import { Searcher } from './search';
import type {
  BoardSeen,
  Catalog,
  CollabStatus,
  EditError,
  EditOutcome,
  PlanEdit,
  PlanState,
  SnapshotOutcome,
} from './types';

/** Edits that don't address units by index: safe to retry once on a fresh state. */
const RETRYABLE = new Set<PlanEdit['kind']>([
  'add',
  'new',
  'save_as',
  'load',
  'rename',
  'import',
  'add_comp',
  'adjust_bonus',
]);
/** Edits that point at a unit (or summon) by index: they go against the board the user saw. */
const PINNED = new Set<PlanEdit['kind']>(['remove', 'place', 'swap', 'place_summon']);

/** An edit, or one worked out from the state it runs against (so it can't aim at a stale index). */
export type EditRequest = PlanEdit | ((s: PlanState) => PlanEdit | null);
export type Sent = EditOutcome & { sent: PlanEdit };

export function usePlanner(bridge: PlannerBridge, onError: (e: EditError) => void) {
  const index = shallowRef<CatalogIndex | null>(null);
  const searcher = shallowRef<Searcher | null>(null);
  const state = shallowRef<PlanState | null>(null);
  const loadError = shallowRef<string | null>(null);
  /** The game's tooltip text; null until it loads, or when there is none. */
  const text = shallowRef<GameText | null>(null);
  /** This game's Collab group as far as the shop has shown it; null when the set has none. */
  const collab = shallowRef<CollabStatus | null>(null);
  /** The champions ticked off this match: the shop has stopped marking them. */
  const done = shallowRef<ReadonlySet<string>>(new Set());
  /** The board Snapshot would copy; null until Rust says. */
  const board = shallowRef<BoardSeen | null>(null);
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
    const idx = new CatalogIndex(withCollab(withLiveBreakpoints(catalog, t), collab.value));
    index.value = idx;
    searcher.value = new Searcher(idx);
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

  // A load that an older one finishes after must win: only the newest request is kept.
  let textAsked = 0;
  async function loadText() {
    const n = ++textAsked;
    try {
      const data = await bridge.gamedata();
      if (n !== textAsked) return;
      text.value = data ? new GameText(data) : null;
      reindex();
    } catch {
      // Tooltips then show names and traits only.
    }
  }

  // Every shop read can change the status; the index only when the group does.
  let collabAsked = 0;
  const acceptCollab = (c: CollabStatus | null) => {
    const regroup = c?.group !== collab.value?.group;
    collab.value = c;
    if (regroup) reindex();
  };
  async function loadCollab() {
    const n = ++collabAsked;
    try {
      const c = await bridge.collab();
      if (n === collabAsked) acceptCollab(c);
    } catch {
      // Collab then stays lobby-dependent.
    }
  }

  /** Picks this game's Collab group; null goes back to what the shop shows. */
  async function pickCollab(group: number | null) {
    collabAsked++;
    acceptCollab(await bridge.pickCollab(group));
  }

  // An answer asked for before a newer list arrived is dropped.
  let doneAsked = 0;
  const acceptDone = (unit_ids: string[]) => {
    doneAsked++;
    done.value = new Set(unit_ids);
  };
  async function loadDone() {
    const n = ++doneAsked;
    try {
      const unit_ids = await bridge.done();
      if (n === doneAsked) acceptDone(unit_ids);
    } catch {
      // The board then shows no ticks until the next one is sent.
    }
  }

  /** Ticks a champion off for the match, or has the shop mark it again. */
  async function setDone(unit_id: string, on: boolean) {
    acceptDone(await bridge.setDone(unit_id, on));
  }

  let boardAsked = 0;
  async function loadBoard() {
    const n = ++boardAsked;
    try {
      const b = await bridge.board();
      if (n === boardAsked) board.value = b;
    } catch {
      // No Snapshot, then.
    }
  }

  void load();
  void loadDone();
  void loadBoard();
  void loadText();
  void loadCollab();
  // Without events the screen still works from edit outcomes.
  void keep(bridge.onState(accept));
  void keep(bridge.onGamedata(() => void loadText()));
  void keep(
    bridge.onCollab((c) => {
      collabAsked++;
      acceptCollab(c);
    })
  );

  void keep(bridge.onDone(acceptDone));
  void keep(
    bridge.onBoard((b) => {
      boardAsked++;
      board.value = b;
    })
  );

  let queue: Promise<unknown> = Promise.resolve();

  /**
   * Applies an edit; null when Rust refused it (onError has been told why) or a worked-out edit
   * found nothing to do. An index edit goes against the revision the user saw when they made it:
   * when an edit queued ahead of it changes the board first, Rust refuses it as stale instead of
   * letting it hit whichever unit moved into that index.
   */
  function send(request: EditRequest): Promise<Sent | null> {
    const seen = state.value?.revision;
    const run = async (): Promise<Sent | null> => {
      for (let attempt = 0; ; attempt++) {
        const s = state.value;
        if (!s) return null;
        const lazy = typeof request === 'function';
        const edit = lazy ? request(s) : request;
        if (!edit) return null;
        const pinned = !lazy && PINNED.has(edit.kind) && seen !== undefined;
        try {
          const out = await bridge.edit(pinned ? seen : s.revision, edit);
          accept(out.state);
          return { ...out, sent: edit };
        } catch (raw) {
          const err = asEditError(raw);
          if (err.code === 'stale_revision') {
            try {
              accept(await bridge.state());
            } catch {
              // Keep the old state; the error below says what happened.
            }
            if (attempt === 0 && (lazy || RETRYABLE.has(edit.kind))) continue;
            onError({ code: err.code, message: 'The plan changed elsewhere. Try again.' });
            return null;
          }
          onError(err);
          return null;
        }
      }
    };
    return inTurn(run);
  }

  /** Runs `job` once the edits sent before it are through. */
  function inTurn<T>(job: () => Promise<T>): Promise<T> {
    const p = queue.then(job, job);
    queue = p;
    return p;
  }

  /** Copies the player's board into the plan "My board", in turn with the edits; null when Rust
   * refused (onError has been told why). */
  function snapshot(): Promise<SnapshotOutcome | null> {
    return inTurn(async () => {
      try {
        const out = await bridge.snapshot();
        accept(out.state);
        return out;
      } catch (e) {
        onError(asEditError(e));
        return null;
      }
    });
  }

  return {
    index,
    searcher,
    state,
    loadError,
    text,
    collab,
    pickCollab,
    done,
    setDone,
    board,
    snapshot,
    send,
  };
}
