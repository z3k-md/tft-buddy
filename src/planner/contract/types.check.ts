// Runtime validators for every type in types.ts and statsTypes.ts, used by types.test.ts to check the shared
// fixtures in crates/planner/tests/fixtures. This file is part of the app's typecheck (test files
// aren't), so the compiler checks here that each validator's output type and the hand-written
// type accept each other: a field renamed in types.ts, or in the fixtures (which Rust
// round-trips), fails `bun run typecheck` or `bun test`.

import type * as T from './types';
import type * as S from './statsTypes';

import {
  array,
  bool,
  five,
  nullable,
  num,
  object,
  oneOf,
  pair,
  record,
  same,
  str,
  tagged,
  uint,
  type Check,
  type Out,
} from '../../check';
import { rank, rankedBy } from '../../api.check';

// ---------------------------------------------------------------------------------------------
// Validators for types.ts

const role = oneOf('tank', 'fighter', 'assassin', 'caster', 'carry', 'specialist', 'unknown');
const catalogUnit = object({
  id: str,
  name: str,
  base_name: str,
  cost: uint,
  traits: array(str),
  range: nullable(uint),
  role,
  slots: uint,
  planner_id: nullable(uint),
  icon: nullable(str),
});
const catalogTrait = object({
  id: str,
  name: str,
  breakpoints: array(uint),
  unique: bool,
  kind: nullable(oneOf('origin', 'class', 'unique')),
  lobby_dependent: bool,
  icon: nullable(str),
});
const itemKind = oneOf('component', 'completed', 'radiant', 'artifact', 'emblem', 'special');
const catalogItem = object({
  id: str,
  name: str,
  kind: itemKind,
  components: nullable(pair(str)),
  grants_trait: nullable(str),
  icon: nullable(str),
});
const catalogSummon = object({
  id: str,
  name: str,
  trait_id: str,
  count: uint,
  empowers_adjacent: bool,
  icon: nullable(str),
});
const catalog = object({
  set: uint,
  version: str,
  units: array(catalogUnit),
  traits: array(catalogTrait),
  items: array(catalogItem),
  summons: array(catalogSummon),
});

const hex = object({ row: uint, col: uint });
const planUnit = object({
  unit_id: str,
  hex: nullable(hex),
});
export const collabStatus = object({
  trait_id: str,
  always: array(str),
  groups: array(array(str)),
  left: array(uint),
  group: nullable(uint),
  picked: nullable(uint),
  told: nullable(uint),
  seen: array(str),
  ruled_out: array(str),
  against: uint,
});
export const collabPickArgs = object({ group: nullable(uint) });
export const doneArgs = object({ unit_id: str, done: bool });
const planSummon = object({ summon_id: str, hex: nullable(hex) });
const planSource = oneOf('mine');
const plan = object({
  id: str,
  name: str,
  source: planSource,
  saved: bool,
  units: array(planUnit),
  summons: array(planSummon),
  bonus_traits: array(str),
  updated_ms: uint,
  schema: uint,
});
const planSummary = object({
  id: str,
  name: str,
  source: planSource,
  saved: bool,
  unit_ids: array(str),
  bonus_traits: array(str),
  updated_ms: uint,
});
const exportRefusal = oneOf('empty', 'too_many', 'no_id');
const teamCodeExport = tagged({
  ok: { code: str },
  refused: { reason: exportRefusal, missing: array(str) },
});
const flagColor = oneOf('green', 'blue', 'red', 'purple', 'orange');
const stripUnit = object({ unit_id: str, name: str, cost: uint, star: nullable(uint), done: bool });
export const planStrip = object({
  rows: array(object({ flag: nullable(flagColor), units: array(stripUnit) })),
});
const planState = object({
  revision: uint,
  active: plan,
  saved: array(planSummary),
  tabs: array(object({ plan_id: str, color: flagColor, lit: bool, browsed: bool })),
  dirty: bool,
  error: nullable(str),
  can_undo: bool,
  team_codes: array(teamCodeExport),
});

const planEdit = tagged({
  add: { unit_id: str, hex: nullable(hex) },
  remove: { index: uint },
  replace: { index: uint, unit_id: str },
  place: { index: uint, hex },
  swap: { a: uint, b: uint },
  place_summon: { index: uint, hex },
  adjust_bonus: { trait_id: str, add: bool },
  fill: { unit_ids: array(str) },
  clear: {},
  undo: {},
  new: { name: nullable(str) },
  save_as: { name: str },
  duplicate: { plan_id: str },
  load: { plan_id: str },
  rename: { plan_id: str, name: str },
  delete: { plan_id: str },
  close: { plan_id: str },
  light: { plan_id: str, on: bool },
  light_only: { plan_id: str },
  import: { code: str, name: nullable(str) },
  add_comp: {
    name: nullable(str),
    unit_ids: array(str),
    bonus_traits: array(str),
    browsed: bool,
  },
});
export const plannerEditArgs = object({ expected_revision: uint, edit: planEdit });
const importShape = { added: array(str), unknown_ids: array(uint), set: str };
const importReport = object(importShape);
const addCompShape = { added: array(str), skipped: array(str) };
const addCompReport = object(addCompShape);
const editReport = tagged({ import: importShape, add_comp: addCompShape });
const editOutcome = object({ state: planState, report: nullable(editReport) });
const editErrorCode = oneOf(
  'stale_revision',
  'unknown_unit',
  'unknown_trait',
  'unknown_plan',
  'bad_index',
  'bad_hex',
  'occupied',
  'too_many_copies',
  'too_many_tabs',
  'nothing_to_undo',
  'bad_name',
  'not_a_code',
  'other_set',
  'no_known_units'
);
const editError = object({ code: editErrorCode, message: str });

const boardSeen = object({ units: uint });
const snapshotOutcome = object({
  state: planState,
  added: uint,
  unread: uint,
  extra: uint,
  round: nullable(str),
  changing: bool,
  emblems_read: bool,
  held: array(object({ unit_id: str, star: uint })),
});

const normRect = object({ x: num, y: num, w: num, h: num });
const shopSlot = object({
  kind: oneOf('empty', 'unknown', 'resolved', 'ambiguous'),
  candidate_ids: array(str),
  confidence: num,
  changed: bool,
  rect: normRect,
});
const shopFrame = object({
  epoch: uint,
  seq: uint,
  t_ms: uint,
  visible: bool,
  slots: five(shopSlot),
});
const shopMark = object({
  index: uint,
  rect: normRect,
  ambiguous: bool,
  unit_id: nullable(str),
  flags: array(flagColor),
});
const shopMarks = object({
  expires_ms: uint,
  marks: array(shopMark),
});

export const caseOf = <V>(c: Check<V>) => array(object({ name: str, note: str, value: c }));
const shopScenario = object({
  plan: str,
  plan_revision: uint,
  steps: array(object({ now_ms: uint, frame: shopFrame, expect: nullable(shopMarks) })),
});

const change = { delta: num, games: uint };
export const fit = object({
  joins: nullable(object(change)),
  replaces: array(object({ unit_id: str, ...change })),
});
const statsLineup = object({ level: uint, unit_ids: array(str), count: uint });
export const statsComp = object({
  key: str,
  name: str,
  core: array(str),
  carries: array(str),
  trait_ids: array(str),
  count: uint,
  avg_place: num,
  top4_rate: num,
  win_rate: num,
  play_rate: num,
  lineups: array(statsLineup),
});
const emblemComp = object({ key: str, count: uint, delta: num });
const emblemHolder = object({ unit_id: str, count: uint, delta: num });
export const statsEmblem = object({
  item_id: str,
  count: uint,
  avg_place: num,
  delta: nullable(num),
  comps: array(emblemComp),
  holders: array(emblemHolder),
});
const statsStatus = tagged({
  off: {},
  loading: {},
  ready: {},
  error: { message: str },
  other_set: { set: uint },
});
const overviewPack = object({
  set: uint,
  patch: str,
  platform: str,
  lobby_floor_score: uint,
  rank: nullable(rank),
  rank_by: rankedBy,
  average: nullable(object({ avg_place: num, top4_rate: num, win_rate: num })),
  sampled_boards: uint,
  comps: array(statsComp),
  items: array(str),
  preferred: record(array(str)),
  held_by: record(array(object({ unit_id: str, count: uint, delta: num }))),
  emblems: array(statsEmblem),
  explorer_boards: nullable(str),
  explorer_status: statsStatus,
});
export const statsOverview = object({
  status: statsStatus,
  fetched_ms: nullable(uint),
  pack: nullable(overviewPack),
});

const traitDepths = object({
  trait_id: str,
  picked: nullable(uint),
  without: nullable(num),
  steps: array(object({ count: uint, average: nullable(num), boards: uint })),
});
const slam = object({
  item_id: str,
  average: nullable(num),
  boards: uint,
  holder: nullable(str),
});
const itemHolder = object({
  unit_id: str,
  average: nullable(num),
  usual: nullable(num),
  boards: uint,
  item_ids: array(str),
});
const compRow = object({
  key: str,
  name: str,
  average: num,
  boards: uint,
  depth: nullable(object({ trait_id: str, count: uint })),
  carriers: array(object({ unit_id: str, item_ids: array(str) })),
  unit_ids: array(str),
  level: uint,
  reroll: nullable(str),
});
const levelCells = array(object({ average: nullable(num), boards: uint }));
const levelGrid = object({
  unit_id: nullable(str),
  all: levelCells,
  stars: array(object({ star: uint, cells: levelCells })),
});
const itemOn = object({ item_id: str, average: num, boards: uint });
const itemsOn = object({ average: nullable(num), items: array(itemOn) });
export const explored = object({
  boards: uint,
  average: nullable(num),
  levels: levelGrid,
  without: array(nullable(num)),
  depths: array(traitDepths),
  slams: array(slam),
  held: array(
    object({ item_id: str, boards: uint, average: nullable(num), holders: array(itemHolder) })
  ),
  carries: array(itemHolder),
  builds: array(
    object({
      unit_id: str,
      average: nullable(num),
      builds: array(object({ item_ids: array(str), average: num, boards: uint })),
      items: array(itemOn),
    })
  ),
  special: nullable(object({ unit_id: str, artifacts: itemsOn, radiants: itemsOn })),
  comps: array(object({ without: array(uint), average: nullable(num), rows: array(compRow) })),
  units: array(object({ unit_id: str, average: nullable(num), boards: uint })),
  items: array(slam),
  traits: array(object({ trait_id: str, count: uint, average: nullable(num), boards: uint })),
});

const finishes = {
  boards: uint,
  average: nullable(num),
  adjusted: nullable(num),
  top4: num,
  win: num,
};
const tableRows = array(
  object({ id: str, at: nullable(uint), holder: nullable(str), ...finishes })
);
export const table = object({
  total: object(finishes),
  overall: nullable(num),
  levels: levelCells,
  stars: tableRows,
  items: tableRows,
  held: array(object({ unit_id: str, rows: tableRows })),
  holders: array(object({ unit_id: str, boards: uint, share: num, with: num, without: num })),
  traits: tableRows,
  comps: tableRows,
});

const levelBoard = object({ average: nullable(num), boards: uint, unit_ids: array(str) });
export const breakdown = object({
  games: uint,
  exact: bool,
  avg_place: num,
  units: array(object({ unit_id: str, item_ids: array(str) })),
  levels: array(levelBoard),
  emblems: array(object({ item_id: str, holder: nullable(str), ...change })),
  joins: array(object({ unit_id: str, ...change })),
  swaps: array(object({ out: str, into: str, ...change })),
  components: array(object({ item_id: str, per_board: num })),
});
const compSlice = object({
  count: uint,
  avg_place: num,
  top4_rate: num,
  win_rate: num,
  lineup: nullable(statsLineup),
});
export const emblemSplit = object({
  key: str,
  with: nullable(compSlice),
  without: nullable(compSlice),
});

export const finish = object({ unit_ids: array(str), kept: uint, top2: num, win: num });

const outcome = object({ count: uint, avg_place: num });
const buildRow = object({
  item_ids: array(str),
  count: uint,
  avg_place: num,
  delta: num,
  thin: bool,
});
export const builds = object({
  unit_id: str,
  holding: array(str),
  average: nullable(outcome),
  held: nullable(outcome),
  builds: array(buildRow),
  items: array(buildRow),
});

// The compiler checks each pair; a mismatch is a type error in `bun run typecheck`.
export const typesMatch = [
  same<Out<typeof catalog>, T.Catalog>(true),
  same<Out<typeof catalogUnit>, T.CatalogUnit>(true),
  same<Out<typeof catalogTrait>, T.CatalogTrait>(true),
  same<Out<typeof catalogItem>, T.CatalogItem>(true),
  same<Out<typeof role>, T.Role>(true),
  same<Out<typeof itemKind>, T.ItemKind>(true),
  same<Out<typeof hex>, T.Hex>(true),
  same<Out<typeof planUnit>, T.PlanUnit>(true),
  same<Out<typeof collabStatus>, T.CollabStatus>(true),
  same<Out<typeof collabPickArgs>, T.CollabPickArgs>(true),
  same<Out<typeof doneArgs>, T.DoneArgs>(true),
  same<Out<typeof planStrip>, T.PlanStrip>(true),
  same<Out<typeof boardSeen>, T.BoardSeen>(true),
  same<Out<typeof snapshotOutcome>, T.SnapshotOutcome>(true),
  same<Out<typeof plan>, T.Plan>(true),
  same<Out<typeof planSummary>, T.PlanSummary>(true),
  same<Out<typeof planState>, T.PlanState>(true),
  same<Out<typeof teamCodeExport>, T.TeamCodeExport>(true),
  same<Out<typeof importReport>, T.ImportReport>(true),
  same<Out<typeof addCompReport>, T.AddCompReport>(true),
  same<Out<typeof planEdit>, T.PlanEdit>(true),
  same<Out<typeof plannerEditArgs>, T.PlannerEditArgs>(true),
  same<Out<typeof editReport>, T.EditReport>(true),
  same<Out<typeof editOutcome>, T.EditOutcome>(true),
  same<Out<typeof editError>, T.EditError>(true),
  same<Out<typeof normRect>, T.NormRect>(true),
  same<Out<typeof shopSlot>, T.ShopSlot>(true),
  same<Out<typeof shopFrame>, T.ShopFrame>(true),
  same<Out<typeof shopMarks>, T.ShopMarks>(true),
  same<Out<typeof shopScenario>, T.ShopScenario>(true),
  same<Out<typeof statsLineup>, S.StatsLineup>(true),
  same<Out<typeof statsComp>, S.StatsComp>(true),
  same<Out<typeof emblemComp>, S.EmblemComp>(true),
  same<Out<typeof emblemHolder>, S.EmblemHolder>(true),
  same<Out<typeof statsEmblem>, S.StatsEmblem>(true),
  same<Out<typeof statsStatus>, S.StatsStatus>(true),
  same<Out<typeof overviewPack>, S.OverviewPack>(true),
  same<Out<typeof statsOverview>, S.StatsOverview>(true),
  same<Out<typeof explored>, S.Explored>(true),
  same<Out<typeof table>, S.Table>(true),
  same<Out<typeof fit>, S.Fit>(true),
  same<Out<typeof breakdown>, S.Breakdown>(true),
  same<Out<typeof emblemSplit>, S.EmblemSplit>(true),
  same<Out<typeof finish>, S.Finish>(true),
  same<Out<typeof outcome>, S.Outcome>(true),
  same<Out<typeof buildRow>, S.BuildRow>(true),
  same<Out<typeof builds>, S.Builds>(true),
];

// ---------------------------------------------------------------------------------------------
// The fixtures, by the shape manifest.json gives each file.

export const SHAPES: Record<string, Check<unknown>> = {
  Catalog: catalog,
  'Case<Plan>[]': caseOf(plan),
  'Case<PlanState>[]': caseOf(planState),
  'Case<PlannerEditArgs>[]': caseOf(plannerEditArgs),
  'Case<EditOutcome>[]': caseOf(editOutcome),
  'Case<EditError>[]': caseOf(editError),
  'Case<TeamCodeExport>[]': caseOf(teamCodeExport),
  'Case<ShopScenario>[]': caseOf(shopScenario),
  'Case<CollabStatus>[]': caseOf(collabStatus),
  'Case<CollabPickArgs>[]': caseOf(collabPickArgs),
  'Case<DoneArgs>[]': caseOf(doneArgs),
  'Case<PlanStrip>[]': caseOf(planStrip),
  'Case<BoardSeen>[]': caseOf(boardSeen),
  'Case<SnapshotOutcome>[]': caseOf(snapshotOutcome),
};
