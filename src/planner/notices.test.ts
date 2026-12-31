// `bun test`. The storage banner: dismissed, it stays away while the same problem lasts, and comes
// back once the problem has cleared and returns.
import { describe, expect, test } from 'bun:test';
import { nextTick, shallowRef } from 'vue';
import pack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { mountSetup } from '../testing';
import { createMockBridge } from './mock/mock';
import { useStorageNotice } from './notices';
import { catalogFromSetpack, type SetPackJson } from './mock/setpack';
import type { PlanState } from './contract/types';

const base = await createMockBridge({ catalog: catalogFromSetpack(pack as SetPackJson) }).state();
const FAILED = 'Could not save the plans: disk full';

function setup() {
  const state = shallowRef<PlanState | null>(base);
  const n = mountSetup(() => useStorageNotice(state)).result;
  const set = async (error: string | null, dirty = false) => {
    state.value = { ...base, error, dirty };
    await nextTick();
  };
  return { n, set };
}

describe('useStorageNotice', () => {
  test('no problem, no banner', () => {
    const { n } = setup();
    expect(n.banner.value).toBeNull();
    expect(n.unsaved.value).toBeNull();
  });

  test('a dismissed problem stays away; a write still failing shows as unsaved', async () => {
    const { n, set } = setup();
    await set(FAILED, true);
    expect(n.banner.value).toBe(FAILED);
    expect(n.unsaved.value).toBeNull();
    n.dismiss();
    expect(n.banner.value).toBeNull();
    expect(n.unsaved.value).toBe(FAILED);
    await set(FAILED, true);
    expect(n.banner.value).toBeNull();
  });

  test('a different problem shows even after one was dismissed', async () => {
    const { n, set } = setup();
    await set(FAILED);
    n.dismiss();
    await set('Restored the plans from a backup');
    expect(n.banner.value).toBe('Restored the plans from a backup');
  });

  test('once the problem clears, the same message coming back is news again', async () => {
    const { n, set } = setup();
    await set(FAILED, true);
    n.dismiss();
    await set(null);
    expect(n.banner.value).toBeNull();
    await set(FAILED, true);
    expect(n.banner.value).toBe(FAILED);
    expect(n.unsaved.value).toBeNull();
  });
});
