// Checks that every shared fixture in crates/planner/tests/fixtures matches types.ts: run with
// `bun test`. The validators, and the compile-time check that they agree with
// types.ts, are in types.check.ts.

import { test } from 'bun:test';
import manifest from '../../../crates/planner/tests/fixtures/manifest.json';
import { SHAPES, plannerEditArgs } from './types.check';

for (const [file, shape] of Object.entries(manifest.files)) {
  test(`fixture ${file} matches types.ts`, async () => {
    const check = SHAPES[shape];
    if (!check) throw new Error(`${file}: no validator for shape ${shape}`);
    const data: unknown = (await import(`../../../crates/planner/tests/fixtures/${file}`)).default;
    check(data, file);
  });
}

test('a validator rejects drift', () => {
  const bad = { expected_revision: 0, edit: { kind: 'undo' }, z: 1 };
  let threw = false;
  try {
    plannerEditArgs(bad, 'bad');
  } catch {
    threw = true;
  }
  if (!threw) throw new Error('an unknown field passed');
});
