// `bun test`. A smoke test of the dev-only mock bridge: every kind of edit applies, and what comes
// back has the shapes types.ts declares. The rules themselves are Rust's, pinned in
// crates/planner/tests/store/; the team-code vectors run through the mock in teamCodes.test.ts.
import { expect, test } from 'bun:test';
import pack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { createMockBridge } from './mock';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import { SHAPES } from '../contract/types.check';
import type { Hex, PlanEdit, PlanState } from '../contract/types';
import { BOARD_COLS, BOARD_ROWS } from '../contract/types';

/** A hex no unit or summon stands on (every unit here is one hex wide). */
function free(s: PlanState): Hex {
  const taken = new Set(
    [...s.active.units, ...s.active.summons].flatMap((u) =>
      u.hex ? [u.hex.row * 10 + u.hex.col] : []
    )
  );
  for (let row = 0; row < BOARD_ROWS; row++)
    for (let col = 0; col < BOARD_COLS; col++) if (!taken.has(row * 10 + col)) return { row, col };
  throw new Error('the board is full');
}

/** Every kind of edit; the compiler holds this to PlanEdit. */
const KINDS: Record<PlanEdit['kind'], true> = {
  add: true,
  remove: true,
  replace: true,
  place: true,
  swap: true,
  place_summon: true,
  adjust_bonus: true,
  fill: true,
  clear: true,
  undo: true,
  new: true,
  save_as: true,
  duplicate: true,
  load: true,
  rename: true,
  delete: true,
  close: true,
  light: true,
  light_only: true,
  import: true,
  add_comp: true,
};

/** Each edit from the state before it. Three Rock champions bring the Infernal Idol to place. */
const STEPS: ((s: PlanState) => PlanEdit)[] = [
  () => ({ kind: 'add', unit_id: 'DA_Olaf19', hex: null }),
  () => ({ kind: 'add', unit_id: 'DA_Swain19', hex: null }),
  () => ({ kind: 'add', unit_id: 'DA_Camille19', hex: null }),
  (s) => ({ kind: 'place', index: 0, hex: free(s) }),
  () => ({ kind: 'swap', a: 0, b: 1 }),
  (s) => ({ kind: 'place_summon', index: 0, hex: free(s) }),
  () => ({ kind: 'adjust_bonus', trait_id: 'DA_Frontman19', add: true }),
  () => ({ kind: 'replace', index: 0, unit_id: 'DA_Jinx19' }),
  () => ({ kind: 'remove', index: 0 }),
  () => ({ kind: 'undo' }),
  () => ({ kind: 'fill', unit_ids: ['DA_Lux19', 'DA_Jinx19'] }),
  () => ({ kind: 'clear' }),
  () => ({ kind: 'import', code: '0243f4434383f43fb41e412400407000TFTSet19', name: null }),
  () => ({ kind: 'save_as', name: 'Saved' }),
  () => ({ kind: 'save_as', name: 'Copy' }),
  () => ({ kind: 'new', name: 'Fresh' }),
  (s) => ({ kind: 'load', plan_id: s.saved[0].id }),
  (s) => ({ kind: 'duplicate', plan_id: s.active.id }),
  (s) => ({ kind: 'light', plan_id: s.saved[0].id, on: true }),
  (s) => ({ kind: 'light_only', plan_id: s.saved[0].id }),
  (s) => ({ kind: 'close', plan_id: s.active.id }),
  (s) => ({ kind: 'rename', plan_id: s.saved[1].id, name: 'Renamed' }),
  (s) => ({ kind: 'delete', plan_id: s.saved[1].id }),
  () => ({
    kind: 'add_comp',
    name: null,
    unit_ids: ['DA_Olaf19', 'DA_Jinx19', 'DA_NotAUnit'],
    bonus_traits: ['DA_Arcanist19'],
    browsed: true,
  }),
];

test('every kind of edit applies through the mock and returns the declared shapes', async () => {
  const b = createMockBridge({ plans: [], catalog: catalogFromSetpack(pack as SetPackJson) });
  let state = await b.state();
  const seen = new Set<string>();
  for (const step of STEPS) {
    const edit = step(state);
    const out = await b.edit(state.revision, edit);
    SHAPES['Case<EditOutcome>[]']([{ name: edit.kind, note: '', value: out }], edit.kind);
    expect({ kind: edit.kind, revision: out.state.revision }).toEqual({
      kind: edit.kind,
      revision: state.revision + 1,
    });
    expect(await b.state()).toEqual(out.state);
    expect(out.report?.kind ?? null).toBe(
      edit.kind === 'import' || edit.kind === 'add_comp' ? edit.kind : null
    );
    seen.add(edit.kind);
    state = out.state;
  }
  expect([...seen].sort()).toEqual(Object.keys(KINDS).sort());
});

test('a board left empty goes unless it is saved and open, as in Rust', async () => {
  const b = createMockBridge({ plans: [], catalog: catalogFromSetpack(pack as SetPackJson) });
  const names = async (edit: PlanEdit) =>
    (await b.edit((await b.state()).revision, edit)).state.saved.map((p) => p.name);
  expect(await names({ kind: 'new', name: null })).toEqual(['New board']);
  await names({ kind: 'add', unit_id: 'DA_Olaf19', hex: null });
  const back: PlanEdit = { kind: 'load', plan_id: (await b.state()).active.id };
  expect(await names({ kind: 'new', name: null })).toEqual(['New board', 'New board']);
  expect(await names(back)).toEqual(['New board']);
  await names({ kind: 'new', name: 'Saved' });
  const plan_id = (await b.state()).active.id;
  expect(await names(back)).toEqual(['New board', 'Saved']);
  expect(await names({ kind: 'close', plan_id })).toEqual(['New board']);
});

test('a board is saved once it is named, as in Rust', async () => {
  const b = createMockBridge({ plans: [], catalog: catalogFromSetpack(pack as SetPackJson) });
  const edit = async (e: PlanEdit) => (await b.edit((await b.state()).revision, e)).state;
  const list = (s: PlanState) => s.saved.map((p) => [p.name, p.saved]);
  await edit({ kind: 'add', unit_id: 'DA_Olaf19', hex: null });
  await edit({ kind: 'new', name: null });
  const s = await edit({ kind: 'add', unit_id: 'DA_Olaf19', hex: null });
  expect(list(s)).toEqual([
    ['New board', false],
    ['New board', false],
  ]);
  // Under the name it has, in place; then a copy.
  await edit({ kind: 'rename', plan_id: s.saved[0].id, name: 'New board' });
  await edit({ kind: 'save_as', name: 'Olaf' });
  expect(list(await edit({ kind: 'save_as', name: 'Olaf copy' }))).toEqual([
    ['New board', true],
    ['Olaf', true],
    ['Olaf copy', true],
  ]);
});

test('a team stands where Rust puts it (crates/planner arrange.rs)', async () => {
  // Without stats, by cost.
  const bridge = createMockBridge({ noStats: true });
  const { units } = await bridge.catalog();
  const team = 'Kayle Jinx Graves Yasuo Lux Garen Leona Viego Galio Jax'.split(' ');
  const [hexes] = await bridge.arrange([
    team.map((name) => units.find((u) => u.name === name)!.id),
  ]);
  const rows = Array.from({ length: BOARD_ROWS }, (_, row) =>
    Array.from(
      { length: BOARD_COLS },
      (_, col) => team[hexes.findIndex((h) => h?.row === row && h.col === col)] ?? '.'
    ).join(' ')
  );
  expect(rows).toEqual([
    '. Garen Galio Jax Viego Leona .',
    'Graves . . . . Yasuo .',
    '. . . . . . .',
    'Kayle Lux . . . . Jinx',
  ]);
});

test('tabs are lit and closed, as in Rust, and each keeps its colour', async () => {
  const b = createMockBridge({ plans: [], catalog: catalogFromSetpack(pack as SetPackJson) });
  const edit = async (e: PlanEdit) => (await b.edit((await b.state()).revision, e)).state;
  const comp = (name: string) =>
    edit({ kind: 'add_comp', name, unit_ids: ['DA_Olaf19'], bonus_traits: [], browsed: false });
  const tabs = (s: PlanState) =>
    s.tabs.map((t) => s.saved.find((p) => p.id === t.plan_id)!.name + (t.lit ? '*' : ''));
  const a = (await comp('A')).active.id;
  const b2 = (await comp('B')).active.id;
  const c = (await comp('C')).active.id;
  expect(tabs(await edit({ kind: 'load', plan_id: a }))).toEqual(['A*', 'B*', 'C']);
  expect(tabs(await edit({ kind: 'light_only', plan_id: b2 }))).toEqual(['A', 'B*', 'C']);
  expect(tabs(await edit({ kind: 'light', plan_id: b2, on: false }))).toEqual(['A', 'B', 'C']);
  await edit({ kind: 'light', plan_id: a, on: true });
  expect(tabs(await edit({ kind: 'light', plan_id: b2, on: true }))).toEqual(['A*', 'B*', 'C']);
  await edit({ kind: 'load', plan_id: c });
  expect(tabs(await edit({ kind: 'light', plan_id: c, on: true }))).toEqual(['A', 'B*', 'C*']);
  expect(tabs(await edit({ kind: 'close', plan_id: a }))).toEqual(['B*', 'C*']);
  const colors = async (name: string) => (await comp(name)).tabs.map((t) => t.color);
  expect(await colors('D')).toEqual(['blue', 'red', 'green']);
  await comp('E');
  expect(await colors('F')).toEqual(['blue', 'red', 'green', 'purple', 'orange']);
  await expect(comp('G')).rejects.toMatchObject({ code: 'too_many_tabs' });
});

test('comps browsed share one tab until something is done with it, as in Rust', async () => {
  const b = createMockBridge({ plans: [], catalog: catalogFromSetpack(pack as SetPackJson) });
  const edit = async (e: PlanEdit) => (await b.edit((await b.state()).revision, e)).state;
  const browse = (name: string, id: string) =>
    edit({ kind: 'add_comp', name, unit_ids: [id], bonus_traits: [], browsed: true });
  const tabs = (s: PlanState) =>
    s.tabs.map((t) => s.saved.find((p) => p.id === t.plan_id)!.name + (t.browsed ? '?' : ''));
  const [{ color }] = (await b.state()).tabs;
  const first = await browse('A', 'DA_Olaf19');
  // A blank board leaves its flag to it.
  expect([tabs(first), first.tabs[0].color, first.tabs[0].lit]).toEqual([['A?'], color, true]);
  const second = await browse('B', 'DA_Jinx19');
  expect(tabs(second)).toEqual(['B?']);
  expect(second.tabs[0].color).toBe(color);
  expect(tabs(await edit({ kind: 'add', unit_id: 'DA_Lux19', hex: null }))).toEqual(['B']);
  const third = await browse('C', 'DA_Olaf19');
  expect(tabs(third)).toEqual(['B', 'C?']);
  await edit({ kind: 'rename', plan_id: third.active.id, name: 'C' });
  expect(tabs(await browse('D', 'DA_Lux19'))).toEqual(['B', 'C', 'D?']);
});
