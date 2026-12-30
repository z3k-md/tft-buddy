// `bun test`. A ranked comp tried on the board: its levels, its picks, and what opening it makes.
import { describe, expect, test } from 'bun:test';
import { shallowRef } from 'vue';
import stats from '../../crates/link/tests/fixtures/stats.json';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { mountSetup, pending, settled } from '../testing';
import { CatalogIndex } from './catalog';
import { toggleEmblem } from './comp';
import type { ListedComp } from './compList';
import { usePreview } from './preview';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { CompAsk, CompView, OverviewPack, StatsComp } from './statsTypes';

const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
const pack = { ...stats, items: [], explorer_boards: 'boards' } as unknown as OverviewPack;
const known = (stats.comps as StatsComp[]).find((c) => c.lineups.length > 1)!;
const [low, high] = known.lineups;
const emblem = index.emblems[0];
const listed: ListedComp = {
  id: known.key,
  key: known.key,
  name: known.name,
  avg_place: known.avg_place,
  count: known.count,
  thin: false,
  top4_rate: null,
  win_rate: null,
  unit_ids: high.unit_ids,
  items: new Map([[high.unit_ids[0], ['DA_VoidStaff']]]),
};
/** The board asked for, its first champion holding the emblem picked. */
const viewOf = (ask: CompAsk): CompView => ({
  board: ask.lineup.map((unit_id, i) => ({
    unit_id,
    item_ids: !i && ask.emblem ? [ask.emblem] : [],
    new: false,
  })),
  games: 1,
  avg_place: 1,
  levels: { unit_id: null, all: [], stars: [] },
  emblems: [],
  swaps: [],
  adds: [],
  components: [],
});

function setup() {
  const asked: { ask: CompAsk; answer: ReturnType<typeof pending<CompView>> }[] = [];
  const preview = mountSetup(() =>
    usePreview({
      index: shallowRef(index),
      pack: shallowRef(pack),
      emblems: shallowRef(null),
      bridge: {
        openComp: (ask) => {
          asked.push({ ask, answer: pending() });
          return asked.at(-1)!.answer.promise;
        },
        arrange: async (teams) => teams.map((t) => t.map((_, col) => ({ row: 0, col }))),
      },
    })
  ).result;
  const reply = async () => {
    const { ask, answer } = asked.at(-1)!;
    answer.resolve(viewOf(ask));
    await settled();
  };
  return { preview, asked, reply };
}

describe('usePreview', () => {
  test('it shows the board the list had at once, then the one Rust answers with', async () => {
    const { preview, reply } = setup();
    preview.show(listed);
    await settled();
    expect(preview.view.value).toBeNull();
    expect(preview.units.value.map((u) => u.unit_id)).toEqual(high.unit_ids);
    expect(preview.team.value.items.get(high.unit_ids[0])).toEqual(['DA_VoidStaff']);
    expect(preview.level.value).toBe(high.level);
    await reply();
    expect(preview.view.value).not.toBeNull();
    expect(preview.team.value.items.get(high.unit_ids[0])).toEqual([]);
  });

  test('another level is another board, and lets go of the picks', async () => {
    const { preview, reply } = setup();
    preview.show(listed);
    await settled();
    await reply();
    preview.picks.value = toggleEmblem(preview.picks.value, emblem.item.id);
    preview.pickLevel(low.level);
    await settled();
    // The other level's answer isn't this one's.
    expect(preview.view.value).toBeNull();
    expect(preview.picks.value.emblem).toBeNull();
    expect(preview.units.value.map((u) => u.unit_id).sort()).toEqual([...low.unit_ids].sort());
    expect(preview.level.value).toBe(low.level);
  });

  test('opened, it is the board with the picks as they are, even before Rust has caught up', async () => {
    const { preview, asked, reply } = setup();
    preview.show(listed);
    await settled();
    await reply();
    expect(await preview.board()).toEqual({ unit_ids: high.unit_ids, bonus_traits: [] });
    preview.picks.value = toggleEmblem(preview.picks.value, emblem.item.id);
    await settled();
    const board = preview.board();
    expect(asked.at(-1)!.ask.emblem).toBe(emblem.item.id);
    await reply();
    expect(await board).toEqual({
      unit_ids: high.unit_ids,
      bonus_traits: [emblem.trait.id],
    });
  });

  test('closing it says whether there was one', async () => {
    const { preview } = setup();
    expect(preview.close()).toBe(false);
    preview.show(listed);
    expect(preview.close()).toBe(true);
    expect(await preview.board()).toBeNull();
    await settled();
    expect(preview.units.value).toEqual([]);
  });
});
