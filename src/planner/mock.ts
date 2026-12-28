// An in-memory planner that stands in for Rust in a plain browser: the bundled set pack as the
// catalog, the fixture plans as the saved list, and every PlanEdit applied the way
// crates/planner documents it (revisions, undo per plan, auto-placement, +1 traits,
// team codes). Good enough to use every screen fully; Rust's reducer is the real one. Stats come
// from a real pack, and the builds from the rows Rust ranked for it (stats_builds.json).
import collabGroups from '../../data/collab.json';
import gamedata from '../../data/gamedata.json';
import pack from '../../data/setpack.json';
import plansFixture from '../../crates/planner/tests/fixtures/plans.json';
import statsPack from '../../crates/link/tests/fixtures/stats.json';
import statsBuilds from '../../crates/link/tests/fixtures/stats_builds.json';
import { fits, hexKey, occupancy, onBoard } from './board';
import type { PlannerBridge } from './bridge';
import { CatalogIndex } from './catalog';
import { autoHex, placeUnplaced, syncSummons } from './mockBoard';
import type { GameData } from './gamedata';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { Builds, ExploreComp, StatsOverview } from './statsTypes';
import type {
  Catalog,
  CatalogUnit,
  CollabStatus,
  EditError,
  EditErrorCode,
  EditOutcome,
  Hex,
  ImportReport,
  EditReport,
  Plan,
  PlanEdit,
  PlanState,
  PlanSummon,
  PlanUnit,
  TeamCodeExport,
} from './types';
import { CODE_SLOTS, MAX_COPIES, MAX_NAME_CHARS, PLAN_SCHEMA } from './types';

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
      sampled_boards: p.sampled_boards,
      comps: clone(p.comps),
      items: [...p.items],
      emblems: clone(p.emblems),
      explorer_boards: 'mock',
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
  let followedId = activeId;
  dropEmpty();
  let revision = 1;
  type Board = { units: PlanUnit[]; summons: PlanSummon[]; bonus_traits: string[] };
  let undo: Board[] = [];
  /** The followed plan's, while another is active. */
  let followedUndo: Board[] = [];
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
      followed_id: followedId,
      saved: plans.map((p) => ({
        id: p.id,
        name: p.name,
        source: p.source,
        unit_ids: p.units.map((u) => u.unit_id),
        bonus_traits: p.bonus_traits,
        saved: p.saved,
        updated_ms: p.updated_ms,
      })),
      dirty: false,
      error: null,
      can_undo: undo.length > 0,
      team_code: exportCode(a),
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

  /** Adds a unit to a plan being made, where auto-placement puts it. */
  function place(p: Plan, unit: CatalogUnit) {
    p.units.push({ unit_id: unit.id, hex: autoHex(p.units, unit, p.summons) });
    p.summons = syncSummons(index, p.units, p.summons);
  }

  /** As Rust: only the active and the followed plan may be empty. */
  function dropEmpty() {
    plans = plans.filter((p) => p.units.length || p.id === activeId || p.id === followedId);
  }

  const isBoard = (p: Plan) => !p.saved && p.name === 'My board';

  /** As Rust's `show`: the followed plan's undo history waits for its return. */
  function show(plan: Plan) {
    if (plan.id === activeId) return;
    if (activeId === followedId) [followedUndo, undo] = [undo, []];
    else if (plan.id === followedId) [undo, followedUndo] = [followedUndo, []];
    else undo = [];
    activeId = plan.id;
  }

  /** As Rust's `follow`. */
  function follow(plan: Plan) {
    show(plan);
    followedId = plan.id;
    followedUndo = [];
    if (isBoard(plan)) plan.name = 'New board';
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
      undo.push(before);
      if (undo.length > 100) undo.shift();
      plan.units = after.units;
      plan.summons = after.summons;
      plan.bonus_traits = after.bonus_traits;
      plan.updated_ms = Date.now();
    };
    switch (edit.kind) {
      case 'add': {
        const unit = index.unit(edit.unit_id);
        if (!unit) throw new Refused('unknown_unit', `No unit ${edit.unit_id}.`);
        if (plan.units.filter((u) => u.unit_id === unit.id).length >= MAX_COPIES)
          throw new Refused('too_many_copies', `Cannot add a third ${unit.name}`);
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
      case 'clear':
        board((u) => {
          u.splice(0);
          return [];
        });
        return null;
      case 'undo': {
        const prev = undo.pop();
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
        plans.push(p);
        follow(p);
        return null;
      }
      case 'save_as': {
        // One never saved is saved where it is; a saved one is copied.
        const name = checkName(edit.name);
        const p = plan.saved ? { ...clone(plan), id: newId() } : plan;
        Object.assign(p, { name, saved: true, updated_ms: Date.now() });
        if (p !== plan) {
          plans.push(p);
          (activeId === followedId ? follow : show)(p);
        }
        return null;
      }
      case 'load': {
        const p = plans.find((x) => x.id === edit.plan_id);
        if (!p) throw new Refused('unknown_plan', 'No such plan.');
        (isBoard(p) ? show : follow)(p);
        return null;
      }
      case 'follow':
        follow(plan);
        return null;
      case 'rename': {
        const p = plans.find((x) => x.id === edit.plan_id);
        if (!p) throw new Refused('unknown_plan', 'No such plan.');
        p.name = checkName(edit.name);
        p.saved = true;
        p.updated_ms = Date.now();
        return null;
      }
      case 'delete': {
        const at = plans.findIndex((x) => x.id === edit.plan_id);
        if (at < 0) throw new Refused('unknown_plan', 'No such plan.');
        const gone = plans[at].id;
        if (activeId !== followedId) {
          if (gone === activeId) show(plans.find((x) => x.id === followedId)!);
          else if (gone === followedId) follow(plan);
        } else if (gone === activeId) {
          if (plans.length === 1) plans.push(emptyPlan(newId(), 'New board'));
          follow(plans[at + 1] ?? plans[at - 1]);
        }
        plans = plans.filter((x) => x.id !== gone);
        return null;
      }
      case 'import': {
        const { units, report } = importCode(edit.code);
        const p = emptyPlan(newId(), edit.name === null ? 'Imported' : checkName(edit.name));
        for (const id of units) place(p, index.unit(id)!);
        plans.push(p);
        follow(p);
        return { kind: 'import', ...report };
      }
      case 'add_comp': {
        const p = emptyPlan(newId(), edit.name === null ? 'Comp' : checkName(edit.name));
        p.bonus_traits = tidyBonus(edit.bonus_traits);
        const added: string[] = [];
        const skipped: string[] = [];
        for (const id of edit.unit_ids) {
          const unit = index.unit(id);
          if (!unit || p.units.filter((u) => u.unit_id === id).length >= MAX_COPIES) {
            skipped.push(id);
            continue;
          }
          place(p, unit);
          added.push(id);
        }
        if (!added.length)
          throw new Refused('no_known_units', "None of the comp's champions are in this set");
        plans.push(p);
        follow(p);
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
      const before = clone({ plans, activeId, followedId, undo, followedUndo });
      let report: EditReport | null;
      try {
        report = apply(edit);
        dropEmpty();
      } catch (e) {
        ({ plans, activeId, followedId, undo, followedUndo } = before);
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
      // As Rust, the plan is back; the harness wraps this to hide its panel.
      if (activeId === followedId) return;
      show(plans.find((p) => p.id === followedId)!);
      revision++;
      const s = state();
      listeners.forEach((cb) => cb(clone(s)));
    },
    async onState(cb) {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    async onOpened(cb) {
      openedListeners.add(cb);
      return () => openedListeners.delete(cb);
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
      // As Rust: into "My board", made the first time, in one undoable step.
      await wait();
      let p = plans.find(isBoard);
      if (!p) plans.push((p = emptyPlan(newId(), 'My board')));
      show(p);
      undo.push(clone({ units: p.units, summons: p.summons, bonus_traits: p.bonus_traits }));
      p.units = standIn();
      p.bonus_traits = [];
      p.summons = syncSummons(index, p.units, []);
      p.updated_ms = Date.now();
      dropEmpty();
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
      };
    },
    async stats() {
      await wait();
      return opts.noStats
        ? { status: { kind: 'off' }, fetched_ms: null, pack: null }
        : statsOverview();
    },
    async explore(holding) {
      // The browser mock has no ranked boards: the fixture's comps, with made-up numbers that move
      // with what is held. Fishbones stands for something no comp holds.
      await wait();
      const catalog = index.catalog;
      const made = catalog.items.filter((i) => i.kind === 'completed' && i.components);
      const crafted: string[] = [];
      const left = [...holding.components].sort();
      for (const { id, components } of made) {
        const at = components!.map((c, i) => left.indexOf(c, i));
        if (at.some((i) => i < 0) || at[0] === at[1]) continue;
        at.sort((a, b) => b - a).forEach((i) => left.splice(i, 1));
        crafted.push(id);
      }
      const items = [...holding.items, ...crafted];
      const artifact = items.find((id) => id === 'DA_Fishbones');
      if (artifact) return { boards: 0, comps: [], drops: [{ id: artifact, boards: 1840 }] };
      const spread = (n: number) => ((n * 7) % 10) / 10;
      const comps: ExploreComp[] = statsPack.comps
        .filter((c) => holding.units.every((id) => c.lineups.some((l) => l.unit_ids.includes(id))))
        .map((c, i) => {
          const holders = c.carries.length ? c.carries : c.core.slice(0, 1);
          return {
            key: c.key,
            name: c.name,
            expected: c.avg_place - (items.length ? spread(i + items.length) / 4 : 0),
            games: items.length ? 4200 - i * 37 : c.count,
            fit: items.length ? 0.7 - spread(i) / 2 : 1,
            crafted,
            left,
            lineup: null,
            carries: holders.slice(0, Math.max(1, items.length)).map((unit_id, u) => ({
              unit_id,
              item_ids: items.filter((_, n) => n % holders.length === u).slice(0, 3),
              next: made.slice(i, i + 6).map((m, n) => ({
                item_id: m.id,
                delta: -0.12 + n * 0.035,
                used: 0.4 - n * 0.05,
              })),
            })),
          };
        })
        .sort((a, b) => a.expected - b.expected);
      return { boards: 4200, comps, drops: [] };
    },
    async openComp(ask) {
      // Made-up numbers too, that change with the picks.
      await wait();
      const comp = statsPack.comps.find((c) => c.key === ask.key)!;
      const made = index.catalog.items.filter((i) => i.kind === 'completed' && i.components);
      const parts = index.catalog.items.filter((i) => i.kind === 'component').slice(0, 8);
      const step = (i: number) => -0.62 + i * 0.17;
      const board = ask.lineup.map((id) => (id === ask.swap?.out ? ask.swap.into : id));
      const others = index.units
        .map((u) => u.id)
        .filter((id) => !board.includes(id) && !ask.lineup.includes(id));
      const adds = [];
      for (let at = 0; at <= ask.adds.length && board.length < 10; at++) {
        const picked = ask.adds.at(at) ?? null;
        const units = others.slice(-6).map((unit_id, i) => ({
          unit_id,
          games: 4000 >> i,
          share: 0.53 / (i + 1),
          delta: step(i),
        }));
        adds.push({
          size: board.length + 1,
          picked,
          units: units.filter((u) => !board.includes(u.unit_id)).slice(0, 5),
        });
        if (picked) board.push(picked);
      }
      const holders = comp.carries.length ? comp.carries : board.slice(0, 1);
      return {
        board: board.map((unit_id, i) => {
          const items = holders.includes(unit_id) ? made.slice(i, i + 3).map((m) => m.id) : [];
          if (ask.emblem && unit_id === holders[0]) items.splice(2, 1, ask.emblem);
          return { unit_id, item_ids: items, new: !ask.lineup.includes(unit_id) };
        }),
        games: 7450 >> (2 * (ask.adds.length + Number(!!ask.emblem) + Number(!!ask.swap))),
        avg_place: 5.2 - (board.length - ask.lineup.length) * 1.4,
        emblems:
          ask.with_emblem === false
            ? []
            : index.emblems.slice(0, 8).map((e, i) => ({
                item_id: e.item.id,
                games: 4600 >> i,
                delta: step(i),
                holders: holders
                  .slice(0, 2)
                  .map((unit_id, h) => ({ unit_id, share: 0.45 - h * 0.2 })),
              })),
        swaps: others.slice(0, 3).map((into, i) => ({
          out: ask.lineup[i],
          into,
          games: 1000 >> i,
          delta: 0.06 + i * 0.2,
        })),
        adds,
        components: parts.map((c, i) => ({ item_id: c.id, per_board: 3.6 - i * 0.25 })),
      };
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
    async onStats() {
      return () => undefined;
    },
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
