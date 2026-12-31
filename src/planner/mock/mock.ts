// An in-memory planner that stands in for Rust in a plain browser: the bundled set pack as the
// catalog, the fixture plans as the saved list, and every PlanEdit applied the way
// crates/planner documents it (revisions, tabs, undo per open plan, auto-placement, +1 traits,
// team codes). Good enough to use every screen fully; Rust's reducer is the real one. Stats come
// from a real pack, and the builds and finishes from the rows Rust ranked for it (stats_builds.json,
// stats_finishes.json).
import collabGroups from '../../../data/collab.json';
import gamedata from '../../../data/gamedata.json';
import pack from '../../../data/setpack.json';
import plansFixture from '../../../crates/planner/tests/fixtures/plans.json';
import statsPack from '../../../crates/link/tests/fixtures/stats.json';
import statsBuilds from '../../../crates/link/tests/fixtures/stats_builds.json';
import statsFinishes from '../../../crates/link/tests/fixtures/stats_finishes.json';
import { fits, hexKey, occupancy, onBoard } from '../board/board';
import { MIN_TEAM } from '../board/breakdown';
import type { PlannerBridge } from '../contract/bridge';
import { CatalogIndex } from '../catalog';
import { closeTab, lightOnly, lightTab, nextTo, setBrowsed, settleTabs } from './mockTabs';
import { arrange, autoHex, placeUnplaced, syncSummons } from './mockBoard';
import type { GameData } from '../tips/gamedata';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import { covers } from '../levels';
import type {
  Breakdown,
  Builds,
  Explored,
  Filter,
  Finishes,
  HeldBy,
  LevelGrid,
  Levels,
  StatsOverview,
  Table,
  Term,
} from '../contract/statsTypes';
import type {
  Catalog,
  CollabStatus,
  EditError,
  EditErrorCode,
  EditOutcome,
  Hex,
  ImportReport,
  EditReport,
  ItemKind,
  Plan,
  PlanEdit,
  PlanState,
  PlanSummon,
  PlanUnit,
  Tab,
  TeamCodeExport,
} from '../contract/types';
import { CODE_SLOTS, MAX_COPIES, MAX_NAME_CHARS, MAX_TABS, PLAN_SCHEMA } from '../contract/types';

class Refused extends Error {
  constructor(
    readonly code: EditErrorCode,
    message: string
  ) {
    super(message);
  }
}

const clone = <T>(v: T): T => JSON.parse(JSON.stringify(v)) as T;

/** The mock's whole store; `createMockBridge` options let tests seed it. */
export interface MockOptions {
  catalog?: Catalog;
  plans?: Plan[];
  activeId?: string;
  /** Simulated latency per call, ms. */
  latency?: number;
  /** No stats server set. */
  noStats?: boolean;
  /** Unit ids ticked off this match. */
  done?: string[];
}

/** Who holds what, of the few champions with builds in the fixture and of its emblems. */
function heldBy(): Record<string, HeldBy[]> {
  const all: Record<string, HeldBy[]> = {};
  for (const { unit_id, holding, items } of statsBuilds as Builds[])
    for (const { item_ids, count, delta } of holding.length ? [] : items)
      (all[item_ids[0]] ??= []).push({ unit_id, count, delta });
  for (const { item_id, holders } of statsPack.emblems) all[item_id] = clone(holders);
  for (const on of Object.values(all)) on.sort((a, b) => b.count - a.count).splice(5);
  return all;
}

/** The fixture pack as `stats_overview` sends it. */
function statsOverview(): StatsOverview {
  const p = statsPack;
  return {
    status: { kind: 'ready' },
    fetched_ms: Date.now(),
    pack: {
      set: p.set,
      patch: p.patch,
      platform: p.platform,
      lobby_floor_score: p.lobby_floor_score,
      rank: null,
      rank_by: 'player',
      average: null,
      sampled_boards: p.sampled_boards,
      comps: clone(p.comps),
      items: [...p.items],
      preferred: Object.fromEntries(
        (statsBuilds as Builds[]).flatMap((b) => {
          const three = b.builds.find((r) => r.item_ids.length === 3);
          return !b.holding.length && three ? [[b.unit_id, three.item_ids]] : [];
        })
      ),
      held_by: heldBy(),
      emblems: clone(p.emblems),
      explorer_boards: 'mock',
      explorer_status: { kind: 'ready' },
    },
  };
}

export function createMockBridge(opts: MockOptions = {}): PlannerBridge {
  const catalog = opts.catalog ?? catalogFromSetpack(pack as SetPackJson);
  const index = new CatalogIndex(catalog);
  let nextId = 100;
  const newId = () => `pl_m${nextId++}`;

  /** +1 traits as Rust keeps them: one entry per emblem, in catalog order. */
  const tidyBonus = (bonus: readonly string[]) =>
    index.emblemTraits.flatMap((t) => bonus.filter((id) => id === t.id));
  /** A loaded plan, repaired as Rust's `repair_plan`: known units, at most MAX_COPIES of each,
   * hexes that fit (the rest auto-placed), +1 traits tidied, summons in step. */
  const repair = (p: Plan): Plan => {
    const copies = new Map<string, number>();
    const kept: PlanUnit[] = [];
    for (const u of p.units) {
      const unit = index.unit(u.unit_id);
      const n = (copies.get(u.unit_id) ?? 0) + 1;
      copies.set(u.unit_id, n);
      if (!unit || n > MAX_COPIES) continue;
      const hex = u.hex && fits(kept, u.hex) ? u.hex : null;
      // As Rust, only these fields are kept: an older plan's marks, goal or stars are dropped.
      kept.push({ unit_id: u.unit_id, hex });
    }
    const summons = p.summons ?? [];
    const bonus_traits = tidyBonus(p.bonus_traits ?? []);
    const units = placeUnplaced(index, kept, summons);
    return { ...p, units, bonus_traits, summons: syncSummons(index, units, summons, bonus_traits) };
  };
  const seed = (opts.plans ?? defaultPlans()).map(clone).map(repair);
  let plans: Plan[] = seed.length ? seed : [emptyPlan(newId(), 'New board')];
  let activeId = opts.activeId ?? plans[0].id;
  dropEmpty();
  let tabs: Tab[] = settleTabs([], plans, activeId);
  let revision = 1;
  /** By plan id. */
  let undo: Record<string, { units: PlanUnit[]; summons: PlanSummon[]; bonus_traits: string[] }[]> =
    {};
  const listeners = new Set<(s: PlanState) => void>();
  const openedListeners = new Set<() => void>();

  const collabListeners = new Set<(c: CollabStatus) => void>();
  /** The player's Collab pick; the mock reads no shop, so every group stays possible. */
  let collabPick: number | null = null;
  const doneListeners = new Set<(unit_ids: string[]) => void>();
  /** Ticked off "this match". */
  const done = new Set<string>(opts.done);
  function collab(): CollabStatus {
    const groups = collabGroups.groups;
    return {
      trait_id: collabGroups.trait,
      always: collabGroups.always,
      groups,
      left: groups.map((_, i) => i),
      group: collabPick,
      picked: collabPick,
      told: null,
      seen: [],
      ruled_out: [],
      against: 0,
    };
  }

  const active = () => plans.find((p) => p.id === activeId)!;

  function state(): PlanState {
    const a = active();
    return clone({
      revision,
      active: a,
      saved: plans.map((p) => ({
        id: p.id,
        name: p.name,
        source: p.source,
        unit_ids: p.units.map((u) => u.unit_id),
        bonus_traits: p.bonus_traits,
        saved: p.saved,
        updated_ms: p.updated_ms,
      })),
      tabs,
      dirty: false,
      error: null,
      can_undo: !!undo[activeId]?.length,
      team_codes: tabs.map((t) => exportCode(find(t.plan_id))),
    });
  }

  /** As Rust's `team_code::export_units`: a unit without a planner id is checked first. */
  function exportCode(plan: Plan): TeamCodeExport {
    const ids = [...new Set(plan.units.map((u) => u.unit_id))];
    const missing = ids.filter((id) => index.unit(id)?.planner_id == null);
    if (missing.length) return { kind: 'refused', reason: 'no_id', missing };
    if (!ids.length) return { kind: 'refused', reason: 'empty', missing: [] };
    if (ids.length > CODE_SLOTS) return { kind: 'refused', reason: 'too_many', missing: [] };
    const pids = ids.map((id) => index.unit(id)!.planner_id!);
    // As Rust: an id a slot can't hold refuses every unit.
    if (pids.some((pid) => pid < 1 || pid > 0xfff))
      return { kind: 'refused', reason: 'no_id', missing: ids };
    const slots = pids.map((pid) => pid.toString(16).padStart(3, '0'));
    while (slots.length < CODE_SLOTS) slots.push('000');
    return { kind: 'ok', code: `02${slots.join('')}TFTSet${catalog.set}` };
  }

  /** As Rust's `team_code::import`. */
  function importCode(text: string): { units: string[]; report: ImportReport } {
    const code = decodeCode(text);
    if (!code) throw new Refused('not_a_code', 'No team code found in the pasted text');
    if (code.version !== 2 || (code.set !== `TFTSet${catalog.set}` && code.set !== 'None')) {
      const set = code.set.startsWith('TFTSet') ? code.set.slice(6).split('_')[0] : code.set;
      const old = code.version === 2 ? '' : ' (an old code format)';
      throw new Refused('other_set', `This code is for Set ${set}${old}, not Set ${catalog.set}`);
    }
    const units: string[] = [];
    const unknown: number[] = [];
    for (const pid of code.ids) {
      const u = catalog.units.find((x) => x.planner_id === pid);
      if (u) units.push(u.id);
      else unknown.push(pid);
    }
    if (!units.length)
      throw new Refused('no_known_units', `No champion in this code is in Set ${catalog.set}`);
    return { units, report: { added: units, unknown_ids: unknown, set: code.set } };
  }

  function checkName(name: string): string {
    const n = name.trim();
    if (!n || [...n].length > MAX_NAME_CHARS)
      throw new Refused('bad_name', `A name needs 1-${MAX_NAME_CHARS} characters.`);
    return n;
  }

  function unitAt(index_: number): PlanUnit {
    const u = active().units[index_];
    if (!u) throw new Refused('bad_index', `No unit at ${index_}.`);
    return u;
  }

  /** Refuses a hex off the board (bad_hex) or that another unit holds (occupied). */
  function checkFits(units: PlanUnit[], hex: Hex, ignore: number[]) {
    if (!onBoard(hex)) throw new Refused('bad_hex', "It doesn't fit there.");
    if (!fits(units, hex, ignore)) throw new Refused('occupied', 'That hex is taken.');
  }

  /** As Rust: only the active plan may be empty, and a saved one while its tab is open. */
  function dropEmpty() {
    const open = (p: Plan) => tabs.some((t) => t.plan_id === p.id);
    plans = plans.filter((p) => p.units.length || p.id === activeId || (p.saved && open(p)));
  }

  function makeActive(plan: Plan) {
    activeId = plan.id;
  }

  /** As Rust's `room`: refuses another tab once all are open. An empty board gives its own up,
   * unless it's saved. */
  function room() {
    const goes = !active().units.length && !active().saved;
    if (tabs.length - (goes ? 1 : 0) >= MAX_TABS)
      throw new Refused('too_many_tabs', `${MAX_TABS} boards are open: close one first`);
  }

  /** Opens a new plan in a tab of its own. */
  function openNew(plan: Plan) {
    room();
    plans.push(plan);
    makeActive(plan);
  }

  /** As Rust's `browse`: a comp takes the tab of the last one browsed. */
  function browse(plan: Plan) {
    const last = tabs.find((t) => t.browsed);
    if (last) {
      tabs = tabs.map((t) => (t === last ? { ...t, plan_id: plan.id } : t));
      plans = [...plans.filter((p) => p.id !== last.plan_id), plan];
      makeActive(plan);
    } else {
      openNew(plan);
      dropEmpty();
      tabs = setBrowsed(settleTabs(tabs, plans, activeId), plan.id, true);
    }
  }

  /** Where a whole team stands, by who holds items in its breakdown. */
  function stand(team: readonly string[], bonus: readonly string[] = []) {
    const known = !opts.noStats && team.length >= 6;
    const { units } = known ? madeUpBreakdown(index, team, bonus) : { units: [] };
    const holders = units.filter((u) => u.item_ids.length > 2).map((u) => u.unit_id);
    return arrange(index, team, bonus, holders);
  }

  /** A comp's champions the set has, and the rest. */
  function pickUnits(unit_ids: readonly string[], bonus: readonly string[]) {
    const added: string[] = [];
    const skipped: string[] = [];
    for (const id of unit_ids) {
      const fits = index.unit(id) && added.filter((a) => a === id).length < MAX_COPIES;
      (fits ? added : skipped).push(id);
    }
    if (!added.length)
      throw new Refused('no_known_units', "None of the comp's champions are in this set");
    const hexes = stand(added, bonus);
    return { added, skipped, units: added.map((unit_id, i) => ({ unit_id, hex: hexes[i] })) };
  }

  /** As Rust's `leave`: the tab beside this one takes over, or a new empty board. */
  function leave(id: string) {
    if (id === activeId) {
      const next = nextTo(tabs, id);
      const plan = plans.find((p) => p.id === next) ?? emptyPlan(newId(), 'New board');
      if (!next) plans.push(plan);
      makeActive(plan);
    }
    tabs = closeTab(tabs, id);
  }

  function find(id: string): Plan {
    const plan = plans.find((p) => p.id === id);
    if (!plan) throw new Refused('unknown_plan', 'No such plan.');
    return plan;
  }

  /** Applies one edit to the store; throws Refused and leaves it untouched when it can't. */
  function apply(edit: PlanEdit): EditReport | null {
    const plan = active();
    // As Rust's `board`: an edit that changes nothing leaves no undo step.
    const board = (
      fn: (units: PlanUnit[], summons: PlanSummon[], bonus: string[]) => string[] | void
    ) => {
      const before = clone({
        units: plan.units,
        summons: plan.summons,
        bonus_traits: plan.bonus_traits,
      });
      const units = clone(plan.units);
      const summons = clone(plan.summons);
      const bonus = fn(units, summons, clone(plan.bonus_traits)) ?? clone(plan.bonus_traits);
      const placed = placeUnplaced(index, units, summons);
      const after = {
        units: placed,
        summons: syncSummons(index, placed, summons, bonus),
        bonus_traits: bonus,
      };
      if (JSON.stringify(after) === JSON.stringify(before)) return;
      const steps = (undo[plan.id] ??= []);
      steps.push(before);
      if (steps.length > 100) steps.shift();
      plan.units = after.units;
      plan.summons = after.summons;
      plan.bonus_traits = after.bonus_traits;
      plan.updated_ms = Date.now();
      tabs = setBrowsed(tabs, plan.id, false);
    };
    const roomFor = (id: string) => {
      const unit = index.unit(id);
      if (!unit) throw new Refused('unknown_unit', `No unit ${id}.`);
      if (plan.units.filter((u) => u.unit_id === id).length >= MAX_COPIES)
        throw new Refused('too_many_copies', `Cannot add a third ${unit.name}`);
      return unit;
    };
    switch (edit.kind) {
      case 'add': {
        const unit = roomFor(edit.unit_id);
        const at = edit.hex;
        if (!at) {
          const hex = autoHex(plan.units, unit, plan.summons);
          board((u) => void u.push({ unit_id: unit.id, hex }));
          return null;
        }
        // As Rust: a unit standing where it lands steps aside to auto-placement.
        const held = occupancy(plan.units).get(hexKey(at));
        const bumped = held === undefined ? [] : [held];
        checkFits(plan.units, at, bumped);
        board((u) => {
          for (const i of bumped) u[i].hex = null;
          u.push({ unit_id: unit.id, hex: { ...at } });
        });
        return null;
      }
      case 'remove':
        unitAt(edit.index);
        board((u) => void u.splice(edit.index, 1));
        return null;
      case 'replace': {
        const { hex } = unitAt(edit.index);
        const { id } = roomFor(edit.unit_id);
        board((u) => void (u[edit.index] = { unit_id: id, hex }));
        return null;
      }
      case 'place': {
        unitAt(edit.index);
        checkFits(plan.units, edit.hex, [edit.index]);
        board((u) => void (u[edit.index].hex = { ...edit.hex }));
        return null;
      }
      case 'swap': {
        const a = unitAt(edit.a);
        const b = unitAt(edit.b);
        if (edit.a === edit.b) throw new Refused('bad_index', 'Swap needs two units.');
        // One hex each: trading them always fits.
        board((u) => {
          u[edit.a].hex = b.hex && { ...b.hex };
          u[edit.b].hex = a.hex && { ...a.hex };
        });
        return null;
      }
      case 'place_summon': {
        const s = plan.summons[edit.index];
        if (!s) throw new Refused('bad_index', `No summon at ${edit.index}.`);
        if (!onBoard(edit.hex)) throw new Refused('bad_hex', "It doesn't fit there.");
        const k = hexKey(edit.hex);
        const held = plan.summons.some((x, j) => j !== edit.index && x.hex && hexKey(x.hex) === k);
        if (occupancy(plan.units).has(k) || held)
          throw new Refused('occupied', 'That hex is taken.');
        board((_, summons) => void (summons[edit.index].hex = { ...edit.hex }));
        return null;
      }
      case 'adjust_bonus': {
        const t = index.trait(edit.trait_id);
        if (!t) throw new Refused('unknown_trait', `No trait ${edit.trait_id}.`);
        if (!index.hasEmblem(t.id)) throw new Refused('unknown_trait', `${t.name} has no emblem`);
        board((_u, _s, bonus) => {
          if (edit.add) return tidyBonus([...bonus, t.id]);
          const i = bonus.indexOf(t.id);
          if (i >= 0) bonus.splice(i, 1);
          return bonus;
        });
        return null;
      }
      case 'fill': {
        const { units } = pickUnits(edit.unit_ids, find(activeId).bonus_traits);
        board((u) => void u.splice(0, u.length, ...units));
        return null;
      }
      case 'clear':
        board((u) => {
          u.splice(0);
          return [];
        });
        return null;
      case 'undo': {
        const prev = undo[plan.id]?.pop();
        if (!prev) throw new Refused('nothing_to_undo', 'Nothing to undo.');
        plan.units = prev.units;
        plan.summons = prev.summons;
        plan.bonus_traits = prev.bonus_traits;
        plan.updated_ms = Date.now();
        return null;
      }
      case 'new': {
        const p = emptyPlan(newId(), edit.name === null ? 'New board' : checkName(edit.name));
        p.saved = edit.name !== null;
        openNew(p);
        return null;
      }
      case 'save_as': {
        // One never saved is saved where it is; a saved one is copied.
        const name = checkName(edit.name);
        const p = plan.saved ? { ...clone(plan), id: newId() } : plan;
        Object.assign(p, { name, saved: true, updated_ms: Date.now() });
        if (p !== plan) {
          openNew(p);
        }
        return null;
      }
      case 'duplicate': {
        const from = find(edit.plan_id);
        const name = from.name.endsWith(' copy') ? from.name : `${from.name} copy`;
        const p = { ...clone(from), id: newId(), name, saved: false, updated_ms: Date.now() };
        openNew(p);
        return null;
      }
      case 'load': {
        const p = find(edit.plan_id);
        if (!tabs.some((t) => t.plan_id === p.id)) room();
        makeActive(p);
        return null;
      }
      case 'rename': {
        const p = find(edit.plan_id);
        p.name = checkName(edit.name);
        p.saved = true;
        p.updated_ms = Date.now();
        return null;
      }
      case 'delete':
      case 'close': {
        const gone = find(edit.plan_id);
        leave(gone.id);
        if (edit.kind === 'delete' || !gone.saved) plans = plans.filter((p) => p !== gone);
        return null;
      }
      case 'light':
        tabs = lightTab(tabs, find(edit.plan_id).id, edit.on, activeId);
        return null;
      case 'light_only':
        tabs = lightOnly(tabs, find(edit.plan_id).id);
        return null;
      case 'import': {
        const { units, report } = importCode(edit.code);
        const p = emptyPlan(newId(), edit.name === null ? 'Imported' : checkName(edit.name));
        const hexes = stand(units);
        p.units = units.map((unit_id, i) => ({ unit_id, hex: hexes[i] }));
        p.summons = syncSummons(index, p.units, []);
        openNew(p);
        return { kind: 'import', ...report };
      }
      case 'add_comp': {
        const p = emptyPlan(newId(), edit.name === null ? 'Comp' : checkName(edit.name));
        p.bonus_traits = tidyBonus(edit.bonus_traits);
        const { added, skipped, units } = pickUnits(edit.unit_ids, p.bonus_traits);
        p.units = units;
        p.summons = syncSummons(index, p.units, [], p.bonus_traits);
        if (edit.browsed) browse(p);
        else openNew(p);
        return { kind: 'add_comp', added, skipped };
      }
    }
  }

  /** The board "in the game": the first fixture plan's units. */
  const standIn = (): PlanUnit[] => clone(repair(defaultPlans()[0]).units);

  const wait = () =>
    opts.latency ? new Promise<void>((r) => setTimeout(r, opts.latency)) : Promise.resolve();

  return {
    async catalog() {
      await wait();
      return clone(catalog);
    },
    async state() {
      await wait();
      return state();
    },
    async edit(expected: number, edit: PlanEdit): Promise<EditOutcome> {
      await wait();
      if (expected !== revision) {
        const err: EditError = {
          code: 'stale_revision',
          message: `Revision ${expected} is stale; the plans are at ${revision}.`,
        };
        throw err;
      }
      const snapshot = { plans: clone(plans), activeId, tabs, undo: clone(undo) };
      let report: EditReport | null;
      try {
        report = apply(edit);
        dropEmpty();
        tabs = settleTabs(tabs, plans, activeId);
      } catch (e) {
        ({ plans, activeId, tabs, undo } = snapshot);
        if (e instanceof Refused) {
          const err: EditError = { code: e.code, message: e.message };
          throw err;
        }
        throw e;
      }
      revision++;
      const s = state();
      queueMicrotask(() => listeners.forEach((cb) => cb(clone(s))));
      return { state: s, report };
    },
    async close() {
      // Nothing to hide in a browser; the harness wraps this to hide its panel.
    },
    async onState(cb) {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    async onOpened(cb) {
      openedListeners.add(cb);
      return () => openedListeners.delete(cb);
    },
    async onClosed() {
      return () => undefined;
    },
    async onSnapshot() {
      return () => undefined;
    },
    async gamedata() {
      return gamedata as unknown as GameData;
    },
    async onGamedata() {
      return () => undefined;
    },
    async collab() {
      return collab();
    },
    async pickCollab(group) {
      collabPick =
        group !== null && group >= 0 && group < collabGroups.groups.length ? group : null;
      const c = collab();
      collabListeners.forEach((cb) => cb(clone(c)));
      return c;
    },
    async onCollab(cb) {
      collabListeners.add(cb);
      return () => collabListeners.delete(cb);
    },
    async done() {
      return [...done].sort();
    },
    async setDone(unit_id, on) {
      if (on) done.add(unit_id);
      else done.delete(unit_id);
      const now = [...done].sort();
      doneListeners.forEach((cb) => cb([...now]));
      return now;
    },
    async onDone(cb) {
      doneListeners.add(cb);
      return () => doneListeners.delete(cb);
    },
    async board() {
      return { units: standIn().length };
    },
    async onBoard() {
      return () => undefined;
    },
    async snapshot() {
      // As Rust: over the active plan, or into a new one when that's saved, in one undoable step.
      await wait();
      if (active().saved) {
        openNew(emptyPlan(newId(), 'New board'));
      }
      const p = active();
      p.name = 'New board';
      const { units, summons, bonus_traits } = p;
      (undo[p.id] ??= []).push(clone({ units, summons, bonus_traits }));
      p.units = standIn();
      p.bonus_traits = [];
      p.summons = syncSummons(index, p.units, []);
      p.updated_ms = Date.now();
      dropEmpty();
      tabs = settleTabs(tabs, plans, activeId);
      revision++;
      const s = state();
      queueMicrotask(() => listeners.forEach((cb) => cb(clone(s))));
      return {
        state: s,
        added: p.units.length,
        unread: 0,
        extra: 0,
        round: '3-2',
        changing: false,
        emblems_read: true,
        held: [
          ...p.units.map((u) => ({ unit_id: u.unit_id, star: 1 })),
          ...['DA_Kayn19', 'DA_Neeko19'].map((unit_id) => ({ unit_id, star: 2 })),
        ],
      };
    },
    async stats() {
      await wait();
      return opts.noStats
        ? { status: { kind: 'off' }, fetched_ms: null, pack: null }
        : statsOverview();
    },
    async arrange(teams) {
      await wait();
      return teams.map((team) => stand(team));
    },
    async explore(terms, levels) {
      await wait();
      return madeUp(index, terms, levels);
    },
    async table(filters, levels) {
      await wait();
      return madeUpTable(index, filters, levels);
    },
    async fit(team, unit_id) {
      await wait();
      // Made up from the names' lengths.
      const change = (id: string, at: number) => ({
        delta: ((id.length * 7 + at * 5) % 13) / 10 - 0.4,
        games: 40 + ((id.length * 31 + at * 57) % 400),
      });
      if (team.length < 3 || team.includes(unit_id)) return { joins: null, replaces: [] };
      const replaces = team.map((id, at) => ({ unit_id: id, ...change(id, at) }));
      return {
        joins: team.length < 10 ? change(unit_id, team.length) : null,
        replaces: replaces.sort((a, b) => a.delta - b.delta),
      };
    },
    async breakdown(unit_ids, bonus_traits) {
      await wait();
      return new Set(unit_ids).size < MIN_TEAM
        ? null
        : madeUpBreakdown(index, unit_ids, bonus_traits);
    },
    async emblemSplit() {
      await wait();
      return statsPack.comps.map((c, i) => {
        const side = (share: number, off: number) => ({
          count: Math.round(c.count * share),
          avg_place: c.avg_place + off,
          top4_rate: c.top4_rate - off / 5,
          win_rate: Math.max(0.02, c.win_rate - off / 12),
          lineup: null,
        });
        const off = 0.2 + ((i * 7) % 10) / 20;
        return { key: c.key, with: side(0.4, -off), without: side(0.6, off * 0.66) };
      });
    },
    async statsBuilds(unit_id, holding) {
      await wait();
      if (opts.noStats) return null;
      const key = (h: string[]) => [...h].sort().join('+');
      const kept = (statsBuilds as Builds[]).find(
        (b) => b.unit_id === unit_id && key(b.holding) === key(holding)
      );
      // Only a few holdings were ranked ahead of time; any other shows as no data.
      const none = { unit_id, holding, average: null, held: null, builds: [], items: [] };
      return clone(kept ? { ...kept, holding } : none);
    },
    async finishes(group) {
      await wait();
      if (opts.noStats) return [];
      const key = [...group].sort().join();
      // Only two groups were ranked ahead of time; any other gets the order for none.
      const kept = statsFinishes.find((f) => f.unit_ids.join() === key) ?? statsFinishes[0];
      return clone(kept.finishes);
    },
    async onStats() {
      return () => undefined;
    },
  };
}

const round = (n: number) => Math.round(n * 100) / 100;

/** A made-up average for some terms: always the same one for the same terms. */
function average(terms: readonly Term[]): number {
  const moves = terms.map((t) => {
    let n = 0;
    for (const c of JSON.stringify(t)) n = (n * 31 + c.charCodeAt(0)) % 997;
    return n / 997 - 0.55;
  });
  return round(terms.length ? 4.4 + moves.reduce((a, b) => a + b, 0) / 2 : 4.5);
}

/** Later levels and more stars place better, on made-up games. */
function madeUpGrid(average: number, boards: number, unit_id: string | null): LevelGrid {
  const cells = (off: number, share: number) =>
    [1.7, 0.85, -0.65, -2.3].map((level, at) => {
      const games = Math.round(boards * share * [0.17, 0.36, 0.38, 0.09][at]);
      const place = Math.min(7.4, Math.max(1.2, average + level + off));
      return { average: games < 8 ? null : round(place), boards: games };
    });
  const stars = [
    { star: 3, cells: cells(-1.4, 0.18) },
    { star: 2, cells: cells(0.2, 0.7) },
    { star: 1, cells: cells(0.8, 0.12) },
  ];
  return { unit_id, all: cells(0, 1), stars: unit_id ? stars : [] };
}

/** Made-up numbers for a board, that change with it. */
function madeUpBreakdown(
  index: CatalogIndex,
  unit_ids: readonly string[],
  bonus: readonly string[]
): Breakdown {
  const team = [...new Set(unit_ids)];
  const place = average([...team, ...bonus].map((id) => ({ kind: 'component', id })));
  const items = index.catalog.items;
  const made = items.filter((i) => i.kind === 'completed' && i.components);
  const dearest = [...team].sort((a, b) => (index.unit(b)?.cost ?? 0) - (index.unit(a)?.cost ?? 0));
  const others = index.units.map((u) => u.id).filter((id) => !team.includes(id));
  const change = (i: number) => ({ delta: round(-0.62 + i * 0.17), games: 4600 >> i });
  const at = (size: number) =>
    size <= team.length
      ? dearest.slice(0, size)
      : [...team, ...others.slice(-(size - team.length))];
  return {
    games: 7450 >> bonus.length,
    exact: team.some((id) => (index.unit(id)?.cost ?? 0) > 4),
    avg_place: place,
    units: unit_ids.map((unit_id) => {
      const i = dearest.indexOf(unit_id);
      return { unit_id, item_ids: i < 3 ? made.slice(i * 3, i * 3 + 3).map((m) => m.id) : [] };
    }),
    levels: madeUpGrid(place, 7450, null).all.map((cell, i) => ({
      ...cell,
      unit_ids: i < 3 ? at(7 + i) : [],
    })),
    emblems: index.emblems
      .slice(0, 5)
      .map((e, i) => ({ item_id: e.item.id, holder: dearest[i % 2], ...change(i) })),
    joins:
      team.length < 10 ? others.slice(-5).map((unit_id, i) => ({ unit_id, ...change(i) })) : [],
    swaps: others.slice(0, 3).map((into, i) => ({ out: dearest.at(-1 - i)!, into, ...change(i) })),
    components: items
      .filter((i) => i.kind === 'component')
      .slice(0, 8)
      .map((c, i) => ({ item_id: c.id, per_board: 3.6 - i * 0.25 })),
  };
}

/** The browser mock has no ranked boards: the fixture pack's comps with the champions typed, and
 * numbers that move with the terms. */
function madeUp(index: CatalogIndex, terms: readonly Term[], levels: Levels | null): Explored {
  const typed = <K extends Term['kind']>(kind: K) =>
    terms.filter((t): t is Extract<Term, { kind: K }> => t.kind === kind);
  const made = index.catalog.items.filter((i) => i.kind === 'completed' && i.components);
  const at = (more: Term) => average([...terms, more]);
  const item = (id: string): Term => ({ kind: 'item', id, on: null });
  const unit = (id: string): Term => ({ kind: 'unit', id, star: 2, exact: false });
  const build = (i: number) => [0, 1, 2].map((n) => made[(i * 3 + n * 5) % made.length].id);
  const boards = Math.round(464_120 / 6 ** Math.min(terms.length, 4));
  const every = terms.length ? average(terms) : 4.5;
  const grid = madeUpGrid(every, boards, typed('unit').at(-1)?.id ?? null);
  const there = grid.all.flatMap((c, at) =>
    !levels || covers(levels, at) ? [c.average ?? 4.5] : []
  );
  const base = levels ? round(there.reduce((a, b) => a + b, 0) / there.length) : every;

  const comps = statsPack.comps
    .filter((c) => typed('unit').every((u) => c.lineups.some((l) => l.unit_ids.includes(u.id))))
    .map((c, i) => {
      const lineup = c.lineups.at(-1);
      const units = lineup?.unit_ids ?? c.core;
      const carriers = [...new Set([...c.carries, ...c.core])].filter((id) => units.includes(id));
      const own = index.traits.find((t) => c.name.startsWith(t.name) && !t.unique);
      return {
        key: c.key,
        name: c.name,
        average: round(c.avg_place + (base - 4.5) / 2),
        boards: Math.round(boards / (i + 5)),
        depth: own ? { trait_id: own.id, count: own.breakpoints[1] ?? own.breakpoints[0] } : null,
        carriers: carriers.slice(0, 4).map((unit_id, u) => ({ unit_id, item_ids: build(i + u) })),
        unit_ids: units.filter((id) => !carriers.slice(0, 4).includes(id)),
        level: lineup?.level ?? 8,
        reroll: i % 3 === 1 ? carriers[0] : null,
      };
    })
    .sort((a, b) => a.average - b.average);
  const depths = [
    ...typed('trait').map((t) => ({ id: t.id, picked: t.count })),
    ...(typed('trait').length ? [] : typed('unit'))
      .flatMap((u) => index.unit(u.id)?.traits ?? [])
      .filter((id) => !index.trait(id)?.unique)
      .slice(0, 2)
      .map((id) => ({ id, picked: null })),
  ].map(({ id, picked }) => {
    const others = terms.filter((t) => t.kind !== 'trait' || t.id !== id);
    return {
      trait_id: id,
      picked,
      without: others.length ? average(others) : 4.5,
      steps: (index.trait(id)?.breakpoints ?? []).map((count, i) => ({
        count,
        average: average([...others, { kind: 'trait', id, count }]),
        boards: boards >> i,
      })),
    };
  });
  const holders = (items: string[]) =>
    index.units.slice(20, 24).map((u, i) => ({
      unit_id: u.id,
      average: at(unit(u.id)),
      usual: null,
      boards: boards >> i,
      item_ids: [...items, ...build(i)].slice(0, 3),
    }));
  const parts = typed('component').map((c) => c.id);
  const makes = made.filter((i) =>
    parts.length === 1
      ? i.components!.includes(parts[0])
      : i.components!.every((c, n) => parts.includes(c, parts.indexOf(i.components![0]) + n))
  );
  const byAverage = <T extends { average: number | null }>(rows: T[]) =>
    rows.sort((a, b) => (a.average ?? 9) - (b.average ?? 9));
  const slam = (id: string, i: number) => ({
    item_id: id,
    average: at(item(id)),
    boards: boards >> 2,
    holder: index.units[20 + (i % 12)].id,
  });
  const some = (kind: ItemKind) =>
    index.catalog.items
      .filter((i) => i.kind === kind)
      .slice(0, 12)
      .map((i, k) => ({
        item_id: i.id,
        average: round(base - 0.27 + k * 0.05),
        boards: 640 - k * 53,
      }));
  const counted = grid.all.filter((_, at) => !levels || covers(levels, at));
  return {
    boards: counted.reduce((sum, c) => sum + c.boards, 0),
    average: base,
    levels: grid,
    without: terms.map((_, i) =>
      terms.length > 1 ? average(terms.filter((_, n) => n !== i)) : 4.5
    ),
    depths,
    slams: byAverage(makes.slice(0, 8).map((i, n) => slam(i.id, n))),
    held: typed('unit').length
      ? []
      : typed('item').map((i) => {
          const special = ['artifact', 'radiant'].includes(index.item(i.id)?.kind ?? '');
          const best = holders([i.id]).map((h, n) => ({
            ...h,
            usual: special ? round((h.average ?? 0) + 0.21 - n * 0.09) : null,
          }));
          return { item_id: i.id, boards, average: base, holders: best };
        }),
    carries:
      typed('trait').length && !typed('unit').length && !typed('item').length ? holders([]) : [],
    builds: typed('unit').map((u, n) => ({
      unit_id: u.id,
      average: base,
      builds: [0, 1, 2].map((i) => ({
        item_ids: build(n + i),
        average: round(base - 0.24 + i * 0.07),
        boards: 2300 >> i,
      })),
      items: made.slice(n * 4, n * 4 + 24).map((i, k) => ({
        item_id: i.id,
        average: round(base - 0.15 + k * 0.03),
        boards: 5100 >> k,
      })),
    })),
    special:
      typed('unit').length === 1
        ? {
            unit_id: typed('unit')[0].id,
            artifacts: { average: base, items: some('artifact') },
            radiants: { average: base, items: some('radiant') },
          }
        : null,
    comps: comps.length ? [{ without: [], average: base, rows: comps.slice(0, 12) }] : [],
    units: byAverage(
      index.units.slice(30, 46).map((u) => ({
        unit_id: u.id,
        average: at(unit(u.id)),
        boards: boards >> 2,
      }))
    ),
    items: byAverage(made.slice(8).map((i, n) => slam(i.id, n))),
    traits: byAverage(
      index.emblemTraits.slice(0, 14).map((t) => ({
        trait_id: t.id,
        count: t.breakpoints[0],
        average: at({ kind: 'trait', id: t.id, count: t.breakpoints[0] }),
        boards: boards >> 3,
      }))
    ),
  };
}

const isOnAnyone = ({ any: [choice, ...others] }: Filter) => {
  const [t, ...more] = choice.all;
  return !others.length && !more.length && t.kind === 'item' && !t.on && !t.without;
};

/** A table whose numbers come from the names, and change with the filters. */
function madeUpTable(
  index: CatalogIndex,
  filters: readonly Filter[],
  levels: Levels | null
): Table {
  const seed = (text: string) => [...text].reduce((n, c) => (n * 31 + c.charCodeAt(0)) % 9973, 7);
  const wanted = filters.flatMap((f) => f.any.flatMap((c) => c.all.filter((t) => !t.without)));
  const every = Math.round(464_120 / 4 ** Math.min(filters.length, 5) / (levels ? 3 : 1));
  const base = round(4.5 - Math.min(filters.length, 5) * 0.09);
  const finishes = (boards: number, average: number, adjusted: number): Finishes => {
    const top4 = Math.min(1, Math.max(0, 0.5 + (4.5 - average) * 0.21));
    return { boards, average, adjusted, top4, win: top4 ** 3 };
  };
  const row = (id: string, at: number | null = null) => {
    const n = seed(`${id} ${at ?? ''} ${filters.length}`);
    const off = (n % 211) / 100 - 1.05;
    const boards = Math.round(every / (1 + (n % 37)));
    const holder = index.units[n % 40].id;
    return { id, at, holder, ...finishes(boards, round(base + off), round(base + off / 2)) };
  };
  const items = index.catalog.items.filter((i) => i.kind !== 'component').map((i) => i.id);
  const held = [...new Set(wanted.flatMap((t) => (t.kind === 'unit' ? [t.id] : [])))];
  return {
    total: finishes(every, base, base),
    overall: 4.5,
    levels: madeUpGrid(base, every, null).all,
    stars: index.units.flatMap((u) => [1, 2, 3].map((star) => row(u.id, star))),
    items: items.map((id) => row(id)),
    held: held.map((unit_id, n) => ({
      unit_id,
      rows: items.filter((_, i) => i % 3 !== n % 3).map((id) => row(id)),
    })),
    holders: filters.some(isOnAnyone)
      ? index.units.map(({ id }) => {
          const { boards, average, adjusted } = row(id);
          const off = ((average ?? 0) - (adjusted ?? 0)) / 3;
          const share = 1 / (2 + (boards % 30));
          return { unit_id: id, boards, share, with: round(base + off), without: base };
        })
      : [],
    traits: index.traits
      .filter((t) => !t.unique)
      .flatMap((t) => t.breakpoints.map((at) => row(t.id, at))),
    comps: statsPack.comps.map((c) => row(c.key)),
  };
}

/**
 * As Rust's `team_code::decode`: the leftmost version 02 code in the text (else a version 01
 * one), glued to no letter or digit on either side; null when there is none or every slot is
 * empty. Its ids are in slot order, empty slots and repeats dropped.
 */
function decodeCode(text: string): { version: number; set: string; ids: number[] } | null {
  for (const [version, width] of [
    [2, 3],
    [1, 2],
  ]) {
    const m = new RegExp(
      `(?<![A-Za-z0-9])0${version}([0-9A-Fa-f]{${width * CODE_SLOTS}})` +
        '(TFTSet\\d+(?:_[A-Za-z0-9]+)*|None)(?![A-Za-z0-9])'
    ).exec(text);
    if (!m) continue;
    const ids: number[] = [];
    for (let i = 0; i < CODE_SLOTS; i++) {
      const id = parseInt(m[1].slice(i * width, (i + 1) * width), 16);
      if (id && !ids.includes(id)) ids.push(id);
    }
    return ids.length ? { version, set: m[2], ids } : null;
  }
  return null;
}

function emptyPlan(id: string, name: string): Plan {
  return {
    id,
    name,
    source: 'mine',
    saved: false,
    units: [],
    summons: [],
    bonus_traits: [],
    updated_ms: Date.now(),
    schema: PLAN_SCHEMA,
  };
}

/** The fixture plans that have units, with readable names. */
function defaultPlans(): Plan[] {
  const cases = plansFixture as { name: string; value: Plan }[];
  const names: Record<string, string> = {
    ionic_spark: 'Ionic Spark Jinx',
    akali_kda: 'K/DA Akali',
    both_akalis_baron: 'Akalis + Baron',
  };
  return cases
    .filter((c) => names[c.name])
    .map((c) => ({ ...clone(c.value), name: names[c.name] }));
}
