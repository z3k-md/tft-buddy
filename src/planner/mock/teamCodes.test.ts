// `bun test`. The shared team-code vectors (crates/planner/tests/fixtures/team_codes.json), run
// through the mock bridge as crates/planner/tests/store/team_codes.rs runs them through Rust: the mock
// reads and writes codes as Rust does.
import { describe, expect, test } from 'bun:test';
import pack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import vectors from '../../../crates/planner/tests/fixtures/team_codes.json';
import { createMockBridge } from './mock';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { Catalog, EditError, Plan, TeamCodeExport } from '../contract/types';
import { PLAN_SCHEMA } from '../contract/types';

/** The frozen Set 19 catalog, fresh for each use. */
const set19 = () => catalogFromSetpack(pack as SetPackJson);

const ERROR: Record<string, EditError['code']> = {
  'other-set': 'other_set',
  'no-known-units': 'no_known_units',
  'not-a-code': 'not_a_code',
};
const REFUSAL: Record<string, string> = {
  empty: 'empty',
  'too-many': 'too_many',
  'no-id': 'no_id',
};

async function importing(text: string) {
  const b = createMockBridge({ plans: [], catalog: set19() });
  const { revision } = await b.state();
  try {
    const out = await b.edit(revision, { kind: 'import', code: text, name: null });
    if (out.report?.kind !== 'import') throw new Error('an import reports what it added');
    return { report: out.report, error: null };
  } catch (e) {
    return { report: null, error: (e as EditError).code };
  }
}

async function exporting(units: string[], catalog: Catalog = set19()): Promise<TeamCodeExport> {
  const plan: Plan = {
    id: 'pl_t',
    name: 'T',
    source: 'mine',
    saved: true,
    units: units.map((unit_id) => ({ unit_id, hex: null })),
    summons: [],
    bonus_traits: [],
    updated_ms: 0,
    schema: PLAN_SCHEMA,
  };
  return (await createMockBridge({ plans: [plan], catalog }).state()).team_codes[0];
}

describe('team codes, as Rust reads and writes them', () => {
  test('decode', async () => {
    for (const d of vectors.decode) {
      const { report } = await importing(d.text);
      expect({ name: d.name, report }).toEqual({
        name: d.name,
        report: { kind: 'import', added: d.units, unknown_ids: [], set: d.set },
      });
    }
  });

  test('encode, and back', async () => {
    for (const e of vectors.encode) {
      if (e.set === vectors.set) {
        expect({ name: e.name, code: await exporting(e.units) }).toEqual({
          name: e.name,
          code: { kind: 'ok', code: e.code },
        });
      }
      const { report } = await importing(e.code);
      expect({ name: e.name, added: report?.added }).toEqual({
        name: e.name,
        added: [...new Set(e.units)],
      });
    }
  });

  test('import', async () => {
    for (const i of vectors.import) {
      const got = await importing(i.text);
      const want: { error: string | null; added?: string[]; unknown?: number[] } =
        'error' in i
          ? { error: ERROR[i.error!], added: undefined, unknown: undefined }
          : { error: null, added: i.units, unknown: i.unknown };
      expect({ name: i.name, ...want }).toEqual({
        name: i.name,
        error: got.error,
        added: got.report?.added,
        unknown: got.report?.unknown_ids,
      });
    }
  });

  test('encode refusals', async () => {
    for (const r of vectors.encode_refused) {
      const got = await exporting(r.units);
      // The mock, like Rust's store, drops units the catalog doesn't know from a loaded plan;
      // a unit without a planner id is checked below with a catalog that has one.
      if (r.error === 'no-id') continue;
      expect(got).toEqual({ kind: 'refused', reason: REFUSAL[r.error] as 'empty', missing: [] });
    }
  });

  test('a unit without a planner id is refused before too many units', async () => {
    const catalog = set19();
    catalog.units.find((u) => u.id === 'DA_Jinx19')!.planner_id = null;
    const units = [...catalog.units.slice(0, 12).map((u) => u.id), 'DA_Jinx19'];
    expect(await exporting(units, catalog)).toEqual({
      kind: 'refused',
      reason: 'no_id',
      missing: ['DA_Jinx19'],
    });
  });

  test('invalid', async () => {
    for (const i of vectors.invalid) {
      expect({ why: i.why, error: (await importing(i.text)).error }).toEqual({
        why: i.why,
        error: 'not_a_code',
      });
    }
  });

  test('what may sit next to a code, as team_code_edge_cases', async () => {
    const ahri = '023e9000000000000000000000000000';
    const added = async (text: string) => (await importing(text)).report?.added;
    expect((await importing(`(${ahri}TFTSet19_Act2)`)).error).toBe('other_set');
    expect((await importing(`${ahri}TFTSet19_ next`)).report?.set).toBe('TFTSet19');
    expect((await importing(`${ahri}TFTSet19abc`)).error).toBe('not_a_code');
    expect((await importing(`${ahri}TFTSet`)).error).toBe('not_a_code');
    expect((await importing(`${ahri}Nonex`)).error).toBe('not_a_code');
    expect(await added(`02zz ${ahri}TFTSet19`)).toEqual(['DA_19_Ahri']);
    expect(await added(`010102030405060708090ATFTSet13 ${ahri}TFTSet19`)).toEqual(['DA_19_Ahri']);
    expect(await added(`é${ahri}TFTSet19é`)).toEqual(['DA_19_Ahri']);
  });
});
