// `bun test`. What the left side shows as the player searches, pins traits and opens emblem stats.
import { describe, expect, test } from 'bun:test';
import { computed, ref, shallowRef } from 'vue';
import stats from '../../crates/link/tests/fixtures/stats.json';
import pack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from './catalog';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { OverviewPack } from './statsTypes';
import { useBrowser } from './useBrowser';

const index = shallowRef(new CatalogIndex(catalogFromSetpack(pack as SetPackJson)));
const [trait, other] = index.value.traits;
const emblem = index.value.emblems[0];

function setup() {
  const statsPack = shallowRef<OverviewPack | null>(stats as unknown as OverviewPack);
  const query = ref('');
  const pinned = ref<string | null>(null);
  const clear = () => {
    query.value = '';
    pinned.value = null;
  };
  const search = { query, pinned, clear };
  const browser = useBrowser(index, { pack: computed(() => statsPack.value) }, search);
  return { search, browser, statsPack };
}

describe('useBrowser', () => {
  test('a search shows champions over any tab, and gives the tab back', () => {
    const { browser, search } = setup();
    browser.open('traits');
    search.query.value = 'jinx';
    expect(browser.shown.value).toBe('units');
    search.query.value = '';
    expect(browser.shown.value).toBe('traits');
  });

  test('a trait clicked twice is pinned, then gone, and leaves the champions up', () => {
    const { browser, search } = setup();
    browser.open('traits');
    browser.pin(trait.id);
    expect(search.pinned.value).toBe(trait.id);
    browser.pin(trait.id);
    expect(search.pinned.value).toBeNull();
    expect(browser.shown.value).toBe('units');
  });

  test('pinning a trait keeps the search; opening a tab drops both', () => {
    const { browser, search } = setup();
    search.query.value = 'ja';
    browser.pin(trait.id);
    expect(search.query.value).toBe('ja');
    browser.open('emblems');
    expect([search.query.value, search.pinned.value]).toEqual(['', null]);
  });

  test('the trait under the pointer lights up over the pinned one', () => {
    const { browser } = setup();
    browser.pin(trait.id);
    browser.hovered.value = other.id;
    expect(browser.lit.value).toBe(other.id);
    browser.hovered.value = null;
    expect(browser.lit.value).toBe(trait.id);
  });

  test('Esc closes an emblem’s stats only while they are up', () => {
    const { browser, search, statsPack } = setup();
    browser.open('emblems');
    expect(browser.closeStats()).toBe(false);
    browser.openStats(emblem.item.id);
    expect(browser.emblem.value).toEqual(emblem);
    search.query.value = 'jinx';
    expect(browser.closeStats()).toBe(false);
    search.query.value = '';
    const had = statsPack.value;
    statsPack.value = null;
    expect(browser.closeStats()).toBe(false);
    statsPack.value = had;
    expect(browser.closeStats()).toBe(true);
    expect(browser.emblem.value).toBeNull();
  });
});
