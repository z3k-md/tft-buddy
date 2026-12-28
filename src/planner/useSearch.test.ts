// `bun test`. The planner's search over the frozen Set 19 set pack: the cursor, Enter, the
// Akalis, "@", a pinned trait and the comps under the champions, as the planner's keys and clicks drive them.
import { describe, expect, test } from 'bun:test';
import { nextTick, ref, shallowRef } from 'vue';
import stats from '../../crates/link/tests/fixtures/stats.json';
import pack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { mountSetup } from '../testing';
import { CatalogIndex } from './catalog';
import { Searcher } from './search';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { StatsComp } from './statsTypes';
import type { PlanSummary } from './types';
import { useSearch } from './useSearch';

const index = new CatalogIndex(catalogFromSetpack(pack as SetPackJson));
const searcher = new Searcher(index);

const plan = (id: string, name: string, ...unit_ids: string[]): PlanSummary => ({
  id,
  name,
  source: 'mine',
  saved: true,
  updated_ms: 0,
  unit_ids,
  bonus_traits: [],
});
const plans = [
  plan('jinx', 'New board 4', 'DA_Jinx19'),
  plan('kayle', 'My reroll', 'DA_Kayle19'),
  plan('active', 'Both', 'DA_Kayle19', 'DA_Jinx19'),
];

function setup() {
  const activeId = ref('active');
  const added: string[] = [];
  const bonus: string[] = [];
  const notes: string[] = [];
  const opened: string[] = [];
  const s = mountSetup(() =>
    useSearch({
      searcher: shallowRef(searcher),
      plans: shallowRef(plans),
      activeId,
      comps: shallowRef(stats.comps as StatsComp[]),
      openPlan: (id) => opened.push(id),
      addComp: (c) => opened.push(c.name),
      add: (id) => added.push(id),
      addBonus: (id) => bonus.push(id),
      notify: (text) => notes.push(text),
    })
  ).result;
  /** Types a query, as the search box does, and lets its watchers run. */
  const type = async (q: string) => {
    s.query.value = q;
    await nextTick();
  };
  return { s, activeId, added, bonus, notes, opened, type };
}

const ids = (units: readonly { id: string }[]) => units.map((u) => u.id).sort();

describe('useSearch', () => {
  test('the arrows move the cursor round the results, and do nothing on the roster', async () => {
    const { s, type } = setup();
    expect(s.results.value.mode).toBe('roster');
    s.move(1);
    expect(s.cursor.value).toBe(0);
    expect(s.cursorMoved.value).toBe(false);

    await type('ja');
    const { saved, meta } = s.comps.value;
    const n = s.results.value.units.length + saved.length + meta.length;
    expect(n).toBeGreaterThan(1);
    s.move(-1);
    expect(s.cursor.value).toBe(n - 1);
    expect(s.cursorMoved.value).toBe(true);
    s.move(1);
    expect(s.cursor.value).toBe(0);
  });

  test('typing puts the cursor back at the top', async () => {
    const { s, type } = setup();
    await type('ja');
    s.move(1);
    await type('j');
    expect(s.cursor.value).toBe(0);
    expect(s.cursorMoved.value).toBe(false);
  });

  test('with a trait pinned that one Akali has, she is the one Enter adds', async () => {
    const { s, added, notes, type } = setup();
    s.pinned.value = index.traits.find((t) => t.name === 'K/DA')!.id;
    await type('akali');
    expect(s.results.value.units.map((u) => u.name)).toEqual(['K/DA Akali']);
    expect(s.results.value.note).toBe('K/DA · 1 unit · Esc clears');
    s.commit();
    expect(added).toEqual(['DA_AkaliKDA19']);
    expect(notes).toEqual([]);
  });

  test('Enter on "akali" picks neither Akali; after ↓ it adds the one picked', async () => {
    const { s, added, notes, type } = setup();
    await type('akali');
    expect(s.results.value.note).toBe('2 Akalis · ↑/↓ to pick one');
    s.commit();
    expect(added).toEqual([]);
    expect(notes).toEqual(['Two Akalis: ↓ to pick one']);
    expect(s.query.value).toBe('akali');

    s.move(1);
    const picked = s.results.value.units[1];
    expect(picked.base_name).toBe('Akali');
    s.commit();
    expect(added).toEqual([picked.id]);
  });

  test('Enter adds and clears the query; Shift+Enter keeps it', async () => {
    const { s, added, type } = setup();
    await type('jinx');
    const jinx = s.results.value.units[0];
    expect(jinx.name).toBe('Jinx');
    s.commitMore();
    expect(added).toEqual([jinx.id]);
    expect(s.query.value).toBe('jinx');
    s.commit();
    expect(added).toEqual([jinx.id, jinx.id]);
    expect(s.query.value).toBe('');
  });

  test('a click adds that result and keeps the query', async () => {
    const { s, added, type } = setup();
    await type('ja');
    const second = s.results.value.units[1];
    s.pick(1);
    expect(added).toEqual([second.id]);
    expect(s.cursor.value).toBe(1);
    expect(s.query.value).toBe('ja');
  });

  test('"@" searches emblem traits, and click and Enter each add one copy', async () => {
    const { s, added, bonus, type } = setup();
    await type('@prodigy');
    expect(s.bonusMode.value).toBe(true);
    expect(s.results.value.mode).toBe('bonus');
    const prodigy = s.results.value.traits[0];
    expect(prodigy.name).toBe('Prodigy');
    s.pick(0);
    expect(s.query.value).toBe('@prodigy');
    s.commit();
    expect(bonus).toEqual([prodigy.id, prodigy.id]);
    expect(added).toEqual([]);
    expect(s.query.value).toBe('');
    expect(s.bonusMode.value).toBe(false);
  });

  test('a pinned trait lists only its units, says so, and resets the cursor', async () => {
    const { s, type } = setup();
    await type('a');
    s.move(1);
    const prodigy = index.traits.find((t) => t.name === 'Prodigy')!;
    s.pinned.value = prodigy.id;
    await nextTick();
    expect(s.cursor.value).toBe(0);
    const found = s.results.value.units;
    expect(found.length).toBeGreaterThan(0);
    expect(found.every((u) => u.traits.includes(prodigy.id))).toBe(true);

    await type('');
    expect(s.results.value.mode).toBe('units');
    expect(ids(s.results.value.units)).toEqual(ids(index.membersOf(prodigy.id)));
    expect(s.results.value.note).toBe(
      `Prodigy · ${s.results.value.units.length} units · Esc clears`
    );
  });

  test('one unit found is "1 unit"', async () => {
    const { s, type } = setup();
    const alone = index.traits.find((t) => index.membersOf(t.id).length === 1)!;
    await type(alone.name);
    expect(s.results.value.note).toBe(`${alone.name} · 1 unit`);
    await type('');
    s.pinned.value = alone.id;
    expect(s.results.value.note).toBe(`${alone.name} · 1 unit · Esc clears`);
  });

  test('a champion also finds the comps with it: the active plan first, then saved, then meta', async () => {
    const { s, added, opened, type } = setup();
    await type('kayle');
    expect(s.results.value.units.map((u) => u.name)).toEqual(['Kayle']);
    expect(s.comps.value.saved.map((p) => p.id)).toEqual(['active', 'kayle']);
    expect(s.comps.value.meta[0].name).toBe('Swiftstriker Kayle');

    // Enter still adds the champion; past it, the cursor opens comps, which ends the search.
    s.commitMore();
    expect(added).toEqual(['DA_Kayle19']);
    s.move(1);
    s.move(1);
    s.commitMore();
    expect(opened).toEqual(['kayle']);
    expect(s.query.value).toBe('');
    await type('kayle');
    s.pick(3);
    expect(opened).toEqual(['kayle', 'Swiftstriker Kayle']);
    expect(added).toHaveLength(1);
  });

  test('Tab jumps between the champions, the saved plans and the meta comps', async () => {
    const { s, type } = setup();
    await type('kayle');
    const at = () => s.cursor.value;
    s.jump(1);
    expect(at()).toBe(1);
    s.move(1);
    s.jump(1);
    expect(at()).toBe(3);
    s.jump(1);
    expect(at()).toBe(0);
    s.jump(-1);
    expect(at()).toBe(3);
  });

  test('a comp found only by its name is what Enter opens', async () => {
    const { s, opened, type } = setup();
    await type('reroll');
    expect(s.results.value.units).toEqual([]);
    s.commit();
    expect(opened).toEqual(['kayle']);
  });

  test('no comps for the roster, one letter, a cost, "@" or a pinned trait alone', async () => {
    const { s, type } = setup();
    const none = { saved: [], meta: [] };
    for (const q of ['', 'k', '4', '@pentakill']) {
      await type(q);
      expect(s.comps.value).toEqual(none);
    }
    const jazz = index.traits.find((t) => t.name === 'Jazz')!;
    await type('');
    s.pinned.value = jazz.id;
    await nextTick();
    expect(s.comps.value).toEqual(none);
    // With a query, the trait narrows the comps as it does the champions.
    await type('kayle');
    expect(s.comps.value.meta.length).toBeGreaterThan(0);
    expect(s.comps.value.meta.every((c) => c.trait_ids.includes(jazz.id))).toBe(true);
  });

  test('hovering a result moves the cursor there, but not on the roster', async () => {
    const { s, type } = setup();
    s.hover(3);
    expect(s.cursor.value).toBe(0);
    expect(s.cursorMoved.value).toBe(false);
    await type('ja');
    s.hover(1);
    expect(s.cursor.value).toBe(1);
    expect(s.cursorMoved.value).toBe(true);
  });

  test('Esc drops the query, then the pinned trait, then has nothing left to drop', async () => {
    const { s, type } = setup();
    s.pinned.value = index.traits[0].id;
    await type('ja');
    expect(s.back()).toBe(true);
    expect(s.query.value).toBe('');
    expect(s.pinned.value).toBe(index.traits[0].id);
    expect(s.back()).toBe(true);
    expect(s.pinned.value).toBeNull();
    expect(s.back()).toBe(false);
  });

  test('another plan starts with nothing pinned', async () => {
    const { s, activeId } = setup();
    s.pinned.value = index.traits[0].id;
    activeId.value = 'kayle';
    await nextTick();
    expect(s.pinned.value).toBeNull();
  });
});
